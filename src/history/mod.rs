//! Local playback history in SQLite: resume positions, recent files and the
//! tracks chosen per file. Nothing here ever leaves the machine.

use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use rusqlite::{Connection, OptionalExtension, params};

const SCHEMA_VERSION: i64 = 1;

/// Do not offer to resume before this many seconds.
const RESUME_MIN_POSITION: f64 = 10.0;
/// Treat a file as finished when this little is left...
const FINISHED_REMAINING: f64 = 20.0;
/// ...or when this fraction of it has been watched.
const FINISHED_FRACTION: f64 = 0.95;

#[derive(Debug, thiserror::Error)]
pub enum HistoryError {
    #[error(transparent)]
    Sqlite(#[from] rusqlite::Error),
    #[error(transparent)]
    Io(#[from] std::io::Error),
}

/// Progress through one file.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Progress {
    pub position: f64,
    pub duration: Option<f64>,
    pub speed: Option<f64>,
    pub audio_track: Option<i64>,
    /// Subtitle track id, or `None` when subtitles were turned off.
    pub subtitle_track: Option<i64>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Entry {
    /// File path or URL.
    pub key: String,
    pub title: String,
    pub position: f64,
    pub duration: Option<f64>,
    pub last_played: i64,
    pub finished: bool,
}

impl Entry {
    /// Fraction watched, from 0 to 1, when the duration is known.
    pub fn progress(&self) -> Option<f64> {
        self.duration.filter(|duration| *duration > 0.0).map(|duration| (self.position / duration).clamp(0.0, 1.0))
    }
}

/// Saved state to restore when a file is opened again.
#[derive(Debug, Clone, PartialEq)]
pub struct ResumePoint {
    /// Where to start, if the file was left part-way through.
    pub position: Option<f64>,
    pub speed: Option<f64>,
    pub audio_track: Option<i64>,
    pub subtitle_track: Option<i64>,
}

/// Whether a position is worth resuming from: not right at the start and not
/// in the closing credits.
pub fn should_resume(position: f64, duration: Option<f64>) -> bool {
    position.is_finite() && position >= RESUME_MIN_POSITION && !is_finished(position, duration)
}

pub fn is_finished(position: f64, duration: Option<f64>) -> bool {
    match duration.filter(|duration| *duration > 0.0) {
        Some(duration) => duration - position <= FINISHED_REMAINING || position / duration >= FINISHED_FRACTION,
        None => false,
    }
}

pub struct History {
    connection: Connection,
}

impl History {
    /// Open (or create) the database. A corrupt file is moved aside and a
    /// fresh database is started, so history problems never stop playback.
    pub fn open(path: &Path) -> Result<History, HistoryError> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        match Self::open_existing(path) {
            Ok(history) => Ok(history),
            Err(error) if path.exists() => {
                let backup = path.with_extension(format!("corrupt-{}", now()));
                tracing::warn!(%error, "the history database is damaged; starting a new one");
                std::fs::rename(path, &backup)?;
                Self::open_existing(path)
            }
            Err(error) => Err(error),
        }
    }

    #[cfg(test)]
    pub fn in_memory() -> Result<History, HistoryError> {
        let history = History { connection: Connection::open_in_memory()? };
        history.migrate()?;
        Ok(history)
    }

    fn open_existing(path: &Path) -> Result<History, HistoryError> {
        let connection = Connection::open(path)?;
        connection.busy_timeout(std::time::Duration::from_secs(2))?;
        // Fail fast on a damaged file instead of at the first query.
        let check: String = connection.query_row("PRAGMA quick_check", [], |row| row.get(0))?;
        if check != "ok" {
            return Err(HistoryError::Sqlite(rusqlite::Error::InvalidQuery));
        }
        let history = History { connection };
        history.migrate()?;
        Ok(history)
    }

    fn migrate(&self) -> Result<(), HistoryError> {
        let version: i64 = self.connection.query_row("PRAGMA user_version", [], |row| row.get(0))?;
        if version < 1 {
            self.connection.execute_batch(
                "BEGIN;
                 CREATE TABLE IF NOT EXISTS media (
                     key TEXT PRIMARY KEY,
                     title TEXT NOT NULL DEFAULT '',
                     position REAL NOT NULL DEFAULT 0,
                     duration REAL,
                     speed REAL,
                     audio_track INTEGER,
                     subtitle_track INTEGER,
                     subtitles_off INTEGER NOT NULL DEFAULT 0,
                     play_count INTEGER NOT NULL DEFAULT 0,
                     last_played INTEGER NOT NULL
                 );
                 CREATE INDEX IF NOT EXISTS media_last_played ON media (last_played DESC);
                 PRAGMA user_version = 1;
                 COMMIT;",
            )?;
        }
        debug_assert_eq!(SCHEMA_VERSION, 1);
        Ok(())
    }

    /// Note that a file was opened (updates recent files).
    pub fn record_opened(&self, key: &str, title: &str) -> Result<(), HistoryError> {
        self.connection.execute(
            "INSERT INTO media (key, title, play_count, last_played) VALUES (?1, ?2, 1, ?3)
             ON CONFLICT (key) DO UPDATE SET
                 title = CASE WHEN excluded.title = '' THEN title ELSE excluded.title END,
                 play_count = play_count + 1,
                 last_played = excluded.last_played",
            params![key, title, now()],
        )?;
        Ok(())
    }

    pub fn save_progress(&self, key: &str, progress: &Progress) -> Result<(), HistoryError> {
        let position = if progress.position.is_finite() { progress.position.max(0.0) } else { 0.0 };
        self.connection.execute(
            "INSERT INTO media (key, position, duration, speed, audio_track, subtitle_track, subtitles_off, last_played)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
             ON CONFLICT (key) DO UPDATE SET
                 position = excluded.position,
                 duration = COALESCE(excluded.duration, duration),
                 speed = excluded.speed,
                 audio_track = excluded.audio_track,
                 subtitle_track = excluded.subtitle_track,
                 subtitles_off = excluded.subtitles_off,
                 last_played = excluded.last_played",
            params![
                key,
                position,
                progress.duration,
                progress.speed,
                progress.audio_track,
                progress.subtitle_track,
                progress.subtitle_track.is_none(),
                now()
            ],
        )?;
        Ok(())
    }

    pub fn resume_point(&self, key: &str) -> Result<Option<ResumePoint>, HistoryError> {
        let row = self
            .connection
            .query_row(
                "SELECT position, duration, speed, audio_track, subtitle_track, subtitles_off, play_count
                 FROM media WHERE key = ?1",
                [key],
                |row| {
                    Ok((
                        row.get::<_, f64>(0)?,
                        row.get::<_, Option<f64>>(1)?,
                        row.get::<_, Option<f64>>(2)?,
                        row.get::<_, Option<i64>>(3)?,
                        row.get::<_, Option<i64>>(4)?,
                        row.get::<_, bool>(5)?,
                        row.get::<_, i64>(6)?,
                    ))
                },
            )
            .optional()?;
        Ok(row.map(|(position, duration, speed, audio_track, subtitle_track, subtitles_off, _)| ResumePoint {
            position: should_resume(position, duration).then_some(position),
            speed,
            audio_track,
            subtitle_track: if subtitles_off { None } else { subtitle_track },
        }))
    }

    /// Most recently played first.
    pub fn recent(&self, limit: usize) -> Result<Vec<Entry>, HistoryError> {
        let mut statement = self.connection.prepare(
            "SELECT key, title, position, duration, last_played FROM media
             WHERE play_count > 0 ORDER BY last_played DESC LIMIT ?1",
        )?;
        let rows = statement.query_map([limit as i64], |row| {
            let position: f64 = row.get(2)?;
            let duration: Option<f64> = row.get(3)?;
            Ok(Entry {
                key: row.get(0)?,
                title: row.get(1)?,
                position,
                duration,
                last_played: row.get(4)?,
                finished: is_finished(position, duration),
            })
        })?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    pub fn remove(&self, key: &str) -> Result<(), HistoryError> {
        self.connection.execute("DELETE FROM media WHERE key = ?1", [key])?;
        Ok(())
    }

    /// Forget everything.
    pub fn clear(&self) -> Result<(), HistoryError> {
        self.connection.execute("DELETE FROM media", [])?;
        self.connection.execute_batch("VACUUM")?;
        Ok(())
    }

    /// Forget positions and track choices but keep recent files.
    pub fn clear_positions(&self) -> Result<(), HistoryError> {
        self.connection.execute(
            "UPDATE media SET position = 0, speed = NULL, audio_track = NULL, subtitle_track = NULL, subtitles_off = 0",
            [],
        )?;
        Ok(())
    }
}

fn now() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |time| time.as_secs() as i64)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resume_policy_skips_start_and_end() {
        assert!(!should_resume(4.0, Some(3600.0)));
        assert!(should_resume(600.0, Some(3600.0)));
        assert!(!should_resume(3590.0, Some(3600.0)), "inside the last 20 seconds");
        assert!(!should_resume(3450.0, Some(3600.0)), "past 95 percent");
        assert!(should_resume(600.0, None), "unknown duration");
        assert!(!should_resume(f64::NAN, None));
    }

    #[test]
    fn records_progress_and_resumes() {
        let history = History::in_memory().unwrap();
        assert_eq!(history.resume_point("/a.mkv").unwrap(), None);
        history.record_opened("/a.mkv", "A").unwrap();
        history
            .save_progress(
                "/a.mkv",
                &Progress {
                    position: 754.2,
                    duration: Some(5400.0),
                    speed: Some(1.25),
                    audio_track: Some(2),
                    subtitle_track: Some(3),
                },
            )
            .unwrap();
        let point = history.resume_point("/a.mkv").unwrap().unwrap();
        assert_eq!(point.position, Some(754.2));
        assert_eq!(point.speed, Some(1.25));
        assert_eq!((point.audio_track, point.subtitle_track), (Some(2), Some(3)));

        history.save_progress("/a.mkv", &Progress { position: 5395.0, ..Progress::default() }).unwrap();
        let point = history.resume_point("/a.mkv").unwrap().unwrap();
        assert_eq!(point.position, None, "finished files start from the beginning");
        assert_eq!(point.subtitle_track, None);
    }

    #[test]
    fn lists_recent_files_newest_first() {
        let history = History::in_memory().unwrap();
        history.record_opened("/one.mkv", "One").unwrap();
        history.record_opened("https://example.com/two.mp4", "Two").unwrap();
        history.connection.execute("UPDATE media SET last_played = 1 WHERE key = '/one.mkv'", []).unwrap();
        history
            .save_progress("/one.mkv", &Progress { position: 30.0, duration: Some(60.0), ..Progress::default() })
            .unwrap();
        history.connection.execute("UPDATE media SET last_played = 1 WHERE key = '/one.mkv'", []).unwrap();
        // Progress saved for a file never opened does not appear in recents.
        history.save_progress("/ghost.mkv", &Progress { position: 30.0, ..Progress::default() }).unwrap();

        let recent = history.recent(10).unwrap();
        let keys: Vec<_> = recent.iter().map(|entry| entry.key.as_str()).collect();
        assert_eq!(keys, ["https://example.com/two.mp4", "/one.mkv"]);
        assert_eq!(recent[1].progress(), Some(0.5));
        assert_eq!(history.recent(1).unwrap().len(), 1);

        history.record_opened("/one.mkv", "").unwrap();
        assert_eq!(history.recent(10).unwrap()[0].title, "One", "empty titles keep the old one");
    }

    #[test]
    fn clearing() {
        let history = History::in_memory().unwrap();
        history.record_opened("/a.mkv", "A").unwrap();
        history.save_progress("/a.mkv", &Progress { position: 100.0, ..Progress::default() }).unwrap();
        history.clear_positions().unwrap();
        assert_eq!(history.resume_point("/a.mkv").unwrap().unwrap().position, None);
        assert_eq!(history.recent(10).unwrap().len(), 1);
        history.remove("/a.mkv").unwrap();
        assert!(history.recent(10).unwrap().is_empty());
        history.record_opened("/b.mkv", "B").unwrap();
        history.clear().unwrap();
        assert!(history.recent(10).unwrap().is_empty());
    }

    #[test]
    fn replaces_a_corrupt_database() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("history.sqlite3");
        std::fs::write(&path, b"this is definitely not an sqlite database, just some bytes.....").unwrap();
        let history = History::open(&path).unwrap();
        history.record_opened("/a.mkv", "A").unwrap();
        assert_eq!(history.recent(5).unwrap().len(), 1);
        let backups = std::fs::read_dir(dir.path())
            .unwrap()
            .filter(|entry| entry.as_ref().unwrap().file_name().to_string_lossy().contains("corrupt"))
            .count();
        assert_eq!(backups, 1);
        drop(history);
        // Reopening the healthy database keeps the data.
        assert_eq!(History::open(&path).unwrap().recent(5).unwrap().len(), 1);
    }
}
