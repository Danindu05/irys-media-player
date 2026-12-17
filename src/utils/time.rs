//! Formatting of playback times.

/// Format seconds as `m:ss` or `h:mm:ss`. Negative values get a leading
/// minus sign; values that are not finite format as `--:--`.
pub fn format_time(seconds: f64) -> String {
    format_time_with(seconds, false)
}

/// Like [`format_time`], but always shows hours when `with_hours` is set, so
/// that times shown next to a long duration keep the same width.
pub fn format_time_with(seconds: f64, with_hours: bool) -> String {
    if !seconds.is_finite() {
        return "--:--".to_owned();
    }
    let sign = if seconds < 0.0 { "-" } else { "" };
    let total = seconds.abs().floor() as u64;
    let (hours, minutes, secs) = (total / 3600, (total / 60) % 60, total % 60);
    if hours > 0 || with_hours {
        format!("{sign}{hours}:{minutes:02}:{secs:02}")
    } else {
        format!("{sign}{minutes}:{secs:02}")
    }
}

/// A short human duration such as `1 h 32 min`, `45 min` or `30 s`.
pub fn format_duration_words(seconds: f64) -> String {
    if !seconds.is_finite() || seconds < 0.0 {
        return String::new();
    }
    let total = seconds.round() as u64;
    let (hours, minutes) = (total / 3600, (total / 60) % 60);
    match (hours, minutes) {
        (0, 0) => format!("{total} s"),
        (0, minutes) => format!("{minutes} min"),
        (hours, 0) => format!("{hours} h"),
        (hours, minutes) => format!("{hours} h {minutes} min"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_minutes_and_hours() {
        assert_eq!(format_time(0.0), "0:00");
        assert_eq!(format_time(5.9), "0:05");
        assert_eq!(format_time(65.0), "1:05");
        assert_eq!(format_time(3600.0), "1:00:00");
        assert_eq!(format_time(3725.4), "1:02:05");
        assert_eq!(format_time(-42.0), "-0:42");
        assert_eq!(format_time(f64::NAN), "--:--");
        assert_eq!(format_time(f64::INFINITY), "--:--");
        assert_eq!(format_time_with(65.0, true), "0:01:05");
    }

    #[test]
    fn formats_durations_in_words() {
        assert_eq!(format_duration_words(30.0), "30 s");
        assert_eq!(format_duration_words(45.0 * 60.0), "45 min");
        assert_eq!(format_duration_words(2.0 * 3600.0), "2 h");
        assert_eq!(format_duration_words(5520.0), "1 h 32 min");
        assert_eq!(format_duration_words(-1.0), "");
    }
}
