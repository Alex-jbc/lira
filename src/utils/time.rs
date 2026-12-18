use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// Convierte una duración a `m:ss` o `h:mm:ss`.
pub fn format_clock(seconds: f64) -> String {
    if !seconds.is_finite() || seconds < 0.0 {
        return "--:--".to_string();
    }
    let total = seconds.round() as u64;
    let (h, m, s) = (total / 3600, (total % 3600) / 60, total % 60);
    if h > 0 {
        format!("{h}:{m:02}:{s:02}")
    } else {
        format!("{m}:{s:02}")
    }
}

/// Duración legible para la vista de información (p. ej. "3 min 42 s").
pub fn format_human(d: Duration) -> String {
    let secs = d.as_secs();
    let (m, s) = (secs / 60, secs % 60);
    if m == 0 {
        format!("{s} s")
    } else {
        format!("{m} min {s} s")
    }
}

/// Marca de tiempo UNIX en milisegundos, usada para invalidar cachés.
pub fn now_millis() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn format_clock_cases() {
        assert_eq!(format_clock(0.0), "0:00");
        assert_eq!(format_clock(9.6), "0:10");
        assert_eq!(format_clock(169.0), "2:49");
        assert_eq!(format_clock(3661.0), "1:01:01");
        assert_eq!(format_clock(-1.0), "--:--");
        assert_eq!(format_clock(f64::NAN), "--:--");
    }

    #[test]
    fn human_duration() {
        assert_eq!(format_human(Duration::from_secs(42)), "42 s");
        assert_eq!(format_human(Duration::from_secs(222)), "3 min 42 s");
    }
}
