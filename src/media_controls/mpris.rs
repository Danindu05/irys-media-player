//! MPRIS over the D-Bus session bus. A thread owns the connection, applies
//! snapshots and emits the change signals, so the UI thread never waits on
//! D-Bus. zbus answers calls on its own executor thread.

use std::collections::HashMap;
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::{Arc, mpsc};
use std::thread;

use zbus::blocking::Connection;
use zbus::blocking::connection::Builder;
use zbus::blocking::object_server::InterfaceRef;
use zbus::interface;
use zbus::object_server::SignalEmitter;
use zbus::zvariant::{ObjectPath, OwnedValue, Value};

use super::{Command, Loop, Snapshot, Status};
use crate::player::media::{MIME_TYPES, URL_SCHEMES};
use crate::player::{MAX_SPEED, MIN_SPEED};

const PATH: &str = "/org/mpris/MediaPlayer2";
const BUS_NAME: &str = "org.mpris.MediaPlayer2.irys";
const NO_TRACK: &str = "/org/mpris/MediaPlayer2/TrackList/NoTrack";

type Handler = Arc<dyn Fn(Command) + Send + Sync>;

pub(super) struct Backend {
    updates: mpsc::Sender<Update>,
    /// Read by clients at any time; MPRIS sends no signal for progress.
    position: Arc<AtomicI64>,
}

enum Update {
    Snapshot(Box<Snapshot>),
    Seeked(i64),
}

impl Backend {
    pub(super) fn start(handle: Handler, _window: &slint::Window) -> Option<Backend> {
        let (updates, receiver) = mpsc::channel();
        let position = Arc::new(AtomicI64::new(0));
        let shared = Arc::clone(&position);
        let spawned = thread::Builder::new().name("mpris".into()).spawn(move || serve(&handle, shared, receiver));
        if let Err(error) = spawned {
            tracing::warn!(%error, "could not start the media controls");
            return None;
        }
        Some(Backend { updates, position })
    }

    pub(super) fn publish(&mut self, snapshot: &Snapshot, _position: f64) {
        let _ = self.updates.send(Update::Snapshot(Box::new(snapshot.clone())));
    }

    pub(super) fn set_position(&mut self, position: f64, seeked: bool) {
        let position = micros(position);
        self.position.store(position, Ordering::Relaxed);
        if seeked {
            let _ = self.updates.send(Update::Seeked(position));
        }
    }
}

/// Publish until the application drops its [`Backend`].
fn serve(handle: &Handler, position: Arc<AtomicI64>, updates: mpsc::Receiver<Update>) {
    let connection = match connect(handle, &position) {
        Ok(connection) => connection,
        Err(error) => {
            tracing::info!(%error, "no media controls: the session bus is unavailable");
            return;
        }
    };
    let player = match connection.object_server().interface::<_, Player>(PATH) {
        Ok(player) => player,
        Err(error) => {
            tracing::warn!(%error, "could not start the media controls");
            return;
        }
    };
    for update in updates {
        let result = match update {
            Update::Snapshot(snapshot) => apply(&player, *snapshot),
            Update::Seeked(position) => zbus::block_on(Player::seeked(player.signal_emitter(), position)),
        };
        if let Err(error) = result {
            tracing::debug!(%error, "could not update the media controls");
        }
    }
}

fn connect(handle: &Handler, position: &Arc<AtomicI64>) -> zbus::Result<Connection> {
    build(BUS_NAME.to_owned(), handle, position).or_else(|_| {
        // Another Irys window owns the name: take one of our own, as the
        // specification suggests.
        build(format!("{BUS_NAME}.instance{}", std::process::id()), handle, position)
    })
}

fn build(name: String, handle: &Handler, position: &Arc<AtomicI64>) -> zbus::Result<Connection> {
    let root = Root { handle: Arc::clone(handle) };
    let player = Player { handle: Arc::clone(handle), position: Arc::clone(position), state: Snapshot::default() };
    Builder::session()?
        .serve_at(PATH, root)?
        .serve_at(PATH, player)?
        .name(name)?
        // zbus would otherwise take the name from another Irys window, which
        // then loses its media controls, and let a later one take it back.
        .replace_existing_names(false)
        .allow_name_replacements(false)
        .build()
}

/// Microseconds, as MPRIS counts time.
fn micros(seconds: f64) -> i64 {
    if seconds.is_finite() { (seconds.max(0.0) * 1_000_000.0) as i64 } else { 0 }
}

/// Store `snapshot` and signal what changed.
fn apply(player: &InterfaceRef<Player>, snapshot: Snapshot) -> zbus::Result<()> {
    let emitter = player.signal_emitter();
    let mut iface = player.get_mut();
    let old = std::mem::replace(&mut iface.state, snapshot);
    let new = &iface.state;
    let metadata = (old.track, &old.title, &old.url, old.duration) != (new.track, &new.title, &new.url, new.duration);
    let changes = [
        (old.status != new.status, Property::Status),
        (metadata, Property::Metadata),
        (old.can_next != new.can_next, Property::CanGoNext),
        (old.can_previous != new.can_previous, Property::CanGoPrevious),
        (old.can_play != new.can_play, Property::CanPlay),
        ((old.status == Status::Stopped) != (new.status == Status::Stopped), Property::CanPause),
        (old.can_seek != new.can_seek, Property::CanSeek),
        (old.volume != new.volume, Property::Volume),
        (old.rate != new.rate, Property::Rate),
        (old.loop_status != new.loop_status, Property::Loop),
        (old.shuffle != new.shuffle, Property::Shuffle),
    ];
    zbus::block_on(async {
        for property in changes.into_iter().filter_map(|(changed, property)| changed.then_some(property)) {
            match property {
                Property::Status => iface.playback_status_changed(emitter).await?,
                Property::Metadata => iface.metadata_changed(emitter).await?,
                Property::CanGoNext => iface.can_go_next_changed(emitter).await?,
                Property::CanGoPrevious => iface.can_go_previous_changed(emitter).await?,
                Property::CanPlay => iface.can_play_changed(emitter).await?,
                Property::CanPause => iface.can_pause_changed(emitter).await?,
                Property::CanSeek => iface.can_seek_changed(emitter).await?,
                Property::Volume => iface.volume_changed(emitter).await?,
                Property::Rate => iface.rate_changed(emitter).await?,
                Property::Loop => iface.loop_status_changed(emitter).await?,
                Property::Shuffle => iface.shuffle_changed(emitter).await?,
            }
        }
        Ok(())
    })
}

#[derive(Debug, Clone, Copy)]
enum Property {
    Status,
    Metadata,
    CanGoNext,
    CanGoPrevious,
    CanPlay,
    CanPause,
    CanSeek,
    Volume,
    Rate,
    Loop,
    Shuffle,
}

/// `org.mpris.MediaPlayer2`: the application itself.
struct Root {
    handle: Handler,
}

#[interface(name = "org.mpris.MediaPlayer2")]
impl Root {
    fn raise(&self) {
        (self.handle)(Command::Raise);
    }

    fn quit(&self) {
        (self.handle)(Command::Quit);
    }

    #[zbus(property(emits_changed_signal = "const"))]
    fn can_quit(&self) -> bool {
        true
    }

    #[zbus(property(emits_changed_signal = "const"))]
    fn can_raise(&self) -> bool {
        true
    }

    #[zbus(property(emits_changed_signal = "const"))]
    fn has_track_list(&self) -> bool {
        false
    }

    #[zbus(property(emits_changed_signal = "const"))]
    fn identity(&self) -> &str {
        crate::APP_NAME
    }

    #[zbus(property(emits_changed_signal = "const"))]
    fn desktop_entry(&self) -> &str {
        crate::APP_ID
    }

    #[zbus(property(emits_changed_signal = "const"))]
    fn supported_uri_schemes(&self) -> Vec<&str> {
        std::iter::once("file").chain(URL_SCHEMES.iter().copied()).collect()
    }

    #[zbus(property(emits_changed_signal = "const"))]
    fn supported_mime_types(&self) -> Vec<&str> {
        MIME_TYPES.to_vec()
    }
}

/// `org.mpris.MediaPlayer2.Player`: playback.
struct Player {
    handle: Handler,
    position: Arc<AtomicI64>,
    state: Snapshot,
}

impl Player {
    fn track_id(&self) -> String {
        track_id(&self.state)
    }
}

/// An object path naming the file playing.
fn track_id(state: &Snapshot) -> String {
    if state.status == Status::Stopped {
        NO_TRACK.to_owned()
    } else {
        format!("/io/github/danindu05/IrysPlayer/track/{}", state.track)
    }
}

fn metadata(state: &Snapshot) -> HashMap<String, OwnedValue> {
    let mut entries: Vec<(&str, Value<'_>)> = Vec::new();
    if let Ok(path) = ObjectPath::try_from(track_id(state)) {
        entries.push(("mpris:trackid", Value::from(path)));
    }
    if state.status != Status::Stopped {
        if let Some(duration) = state.duration {
            entries.push(("mpris:length", Value::from(micros(duration))));
        }
        if !state.title.is_empty() {
            entries.push(("xesam:title", Value::from(state.title.as_str())));
        }
        if !state.url.is_empty() {
            entries.push(("xesam:url", Value::from(state.url.as_str())));
        }
    }
    entries
        .into_iter()
        .filter_map(|(key, value)| OwnedValue::try_from(value).ok().map(|value| (key.to_owned(), value)))
        .collect()
}

#[interface(name = "org.mpris.MediaPlayer2.Player")]
impl Player {
    fn next(&self) {
        (self.handle)(Command::Next);
    }

    fn previous(&self) {
        (self.handle)(Command::Previous);
    }

    fn pause(&self) {
        (self.handle)(Command::Pause);
    }

    fn play_pause(&self) {
        (self.handle)(Command::PlayPause);
    }

    fn stop(&self) {
        (self.handle)(Command::Stop);
    }

    fn play(&self) {
        (self.handle)(Command::Play);
    }

    /// `offset` in microseconds.
    fn seek(&self, offset: i64) {
        (self.handle)(Command::SeekBy(offset as f64 / 1_000_000.0));
    }

    /// Ignored unless `track_id` names the file playing, as the
    /// specification requires.
    fn set_position(&self, track_id: ObjectPath<'_>, position: i64) {
        if track_id.as_str() == self.track_id() && position >= 0 {
            (self.handle)(Command::SeekTo(position as f64 / 1_000_000.0));
        }
    }

    fn open_uri(&self, uri: &str) {
        (self.handle)(Command::Open(uri.to_owned()));
    }

    #[zbus(signal)]
    async fn seeked(emitter: &SignalEmitter<'_>, position: i64) -> zbus::Result<()>;

    #[zbus(property)]
    fn playback_status(&self) -> &str {
        match self.state.status {
            Status::Playing => "Playing",
            Status::Paused => "Paused",
            Status::Stopped => "Stopped",
        }
    }

    #[zbus(property)]
    fn loop_status(&self) -> &str {
        match self.state.loop_status {
            Loop::None => "None",
            Loop::Track => "Track",
            Loop::Playlist => "Playlist",
        }
    }

    #[zbus(property)]
    fn set_loop_status(&mut self, value: String) {
        let mode = match value.as_str() {
            "Track" => Loop::Track,
            "Playlist" => Loop::Playlist,
            _ => Loop::None,
        };
        (self.handle)(Command::SetLoop(mode));
    }

    #[zbus(property)]
    fn rate(&self) -> f64 {
        self.state.rate
    }

    /// A rate of zero means pause, which the specification leaves to
    /// `Pause`; out-of-range rates are clamped by the application.
    #[zbus(property)]
    fn set_rate(&mut self, rate: f64) {
        if rate > 0.0 && rate.is_finite() {
            (self.handle)(Command::SetRate(rate));
        }
    }

    #[zbus(property)]
    fn shuffle(&self) -> bool {
        self.state.shuffle
    }

    #[zbus(property)]
    fn set_shuffle(&mut self, shuffle: bool) {
        (self.handle)(Command::SetShuffle(shuffle));
    }

    #[zbus(property)]
    fn metadata(&self) -> HashMap<String, OwnedValue> {
        metadata(&self.state)
    }

    #[zbus(property)]
    fn volume(&self) -> f64 {
        self.state.volume
    }

    #[zbus(property)]
    fn set_volume(&mut self, volume: f64) {
        if volume.is_finite() {
            (self.handle)(Command::SetVolume(volume.clamp(0.0, 1.0)));
        }
    }

    #[zbus(property(emits_changed_signal = "false"))]
    fn position(&self) -> i64 {
        self.position.load(Ordering::Relaxed)
    }

    #[zbus(property(emits_changed_signal = "const"))]
    fn minimum_rate(&self) -> f64 {
        MIN_SPEED
    }

    #[zbus(property(emits_changed_signal = "const"))]
    fn maximum_rate(&self) -> f64 {
        MAX_SPEED
    }

    #[zbus(property)]
    fn can_go_next(&self) -> bool {
        self.state.can_next
    }

    #[zbus(property)]
    fn can_go_previous(&self) -> bool {
        self.state.can_previous
    }

    #[zbus(property)]
    fn can_play(&self) -> bool {
        self.state.can_play
    }

    #[zbus(property)]
    fn can_pause(&self) -> bool {
        self.state.status != Status::Stopped
    }

    #[zbus(property)]
    fn can_seek(&self) -> bool {
        self.state.can_seek
    }

    #[zbus(property(emits_changed_signal = "const"))]
    fn can_control(&self) -> bool {
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_microseconds() {
        assert_eq!(micros(1.5), 1_500_000);
        assert_eq!(micros(-3.0), 0);
        assert_eq!(micros(f64::NAN), 0);
    }

    #[test]
    fn describes_the_file_playing() {
        let stopped = Snapshot::default();
        let entries = metadata(&stopped);
        assert_eq!(entries.len(), 1);
        assert_eq!(track_id(&stopped), NO_TRACK);

        let playing = Snapshot {
            status: Status::Playing,
            track: 7,
            title: "Film".into(),
            url: "file:///films/Film.mkv".into(),
            duration: Some(90.5),
            ..Snapshot::default()
        };
        let entries = metadata(&playing);
        assert_eq!(track_id(&playing), "/io/github/danindu05/IrysPlayer/track/7");
        assert_eq!(i64::try_from(&entries["mpris:length"]).unwrap(), 90_500_000);
        assert_eq!(<&str>::try_from(&entries["xesam:title"]).unwrap(), "Film");
        assert!(ObjectPath::try_from(track_id(&playing)).is_ok());
    }
}
