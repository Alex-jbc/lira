//! Parser de letras LRC y cálculo de la línea activa.
//!
//! Se prioriza LRC sincronizado; si el archivo no contiene marcas de tiempo se
//! devuelve [`Lyrics::Plain`] y la interfaz debe mostrarlo como letra sin
//! sincronizar (sin resaltado inventado).

use std::time::Duration;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LyricLine {
    pub time: Duration,
    pub text: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LyricMeta {
    pub title: Option<String>,
    pub artist: Option<String>,
    pub album: Option<String>,
    pub author: Option<String>,
    /// Desplazamiento declarado en el archivo, en milisegundos.
    pub offset_ms: i64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Lyrics {
    /// Letra con marcas de tiempo ordenadas.
    Synced {
        lines: Vec<LyricLine>,
        meta: LyricMeta,
    },
    /// Letra sin marcas de tiempo: solo texto.
    Plain { lines: Vec<String>, meta: LyricMeta },
}

impl Lyrics {
    pub fn is_synced(&self) -> bool {
        matches!(self, Self::Synced { .. })
    }

    pub fn is_empty(&self) -> bool {
        match self {
            Self::Synced { lines, .. } => lines.is_empty(),
            Self::Plain { lines, .. } => lines.is_empty(),
        }
    }

    pub fn meta(&self) -> &LyricMeta {
        match self {
            Self::Synced { meta, .. } | Self::Plain { meta, .. } => meta,
        }
    }

    pub fn lines(&self) -> &[LyricLine] {
        match self {
            Self::Synced { lines, .. } => lines,
            Self::Plain { .. } => &[],
        }
    }

    pub fn plain_lines(&self) -> &[String] {
        match self {
            Self::Plain { lines, .. } => lines,
            Self::Synced { .. } => &[],
        }
    }

    /// Índice de la línea activa para `position` (incluye desplazamiento de
    /// usuario en milisegundos). `None` antes de la primera marca.
    pub fn active_index(&self, position: Duration, user_offset_ms: i64) -> Option<usize> {
        let Self::Synced { lines, .. } = self else {
            return None;
        };
        if lines.is_empty() {
            return None;
        }
        let adjusted = position.as_millis() as i64 + user_offset_ms;
        if adjusted < 0 {
            return None;
        }
        let adjusted = Duration::from_millis(adjusted as u64);
        // Última línea con time <= adjusted.
        let idx = lines.partition_point(|line| line.time <= adjusted);
        if idx == 0 { None } else { Some(idx - 1) }
    }
}

/// Parsea un documento LRC. Nunca falla: el contenido inválido se ignora y,
/// si no hay marcas de tiempo, se devuelve la letra como texto plano.
pub fn parse(input: &str) -> Lyrics {
    let mut meta = LyricMeta::default();
    let mut timed: Vec<(i64, String)> = Vec::new();
    let mut plain: Vec<String> = Vec::new();
    let mut saw_timestamp = false;

    for raw in input.lines() {
        let line = raw.trim();
        if line.is_empty() {
            continue;
        }
        let (stamps, rest) = scan_tags(line, &mut meta);

        if stamps.is_empty() {
            if !rest.is_empty() {
                plain.push(rest);
            }
            continue;
        }
        if rest.is_empty() {
            continue;
        }
        saw_timestamp = true;
        for stamp in stamps {
            timed.push((stamp, rest.clone()));
        }
    }

    if !saw_timestamp {
        return Lyrics::Plain { lines: plain, meta };
    }

    // El offset se aplica después de leer todas las etiquetas, porque puede
    // aparecer al final del archivo.
    for (time, _) in timed.iter_mut() {
        *time += meta.offset_ms;
    }
    timed.sort_by_key(|(t, _)| *t);
    let lines = timed
        .into_iter()
        .map(|(ms, text)| LyricLine {
            time: Duration::from_millis(ms.max(0) as u64),
            text,
        })
        .collect();

    Lyrics::Synced { lines, meta }
}

/// Extrae etiquetas `[..]` del inicio de la línea.
/// Devuelve las marcas de tiempo (en ms) y el texto restante.
fn scan_tags(line: &str, meta: &mut LyricMeta) -> (Vec<i64>, String) {
    let mut stamps = Vec::new();
    let mut rest = line;
    while let Some(stripped) = rest.strip_prefix('[') {
        let Some(end) = stripped.find(']') else { break };
        let tag = &stripped[..end];
        let after = &stripped[end + 1..];

        if let Some(ms) = parse_timestamp(tag) {
            stamps.push(ms);
            rest = after;
            continue;
        }

        // Metadatos comunes; se acepta cualquier otro ignorándolo.
        if let Some((key, value)) = tag.split_once(':') {
            let value = value.trim();
            match key.trim().to_ascii_lowercase().as_str() {
                "ti" => meta.title = Some(value.to_string()),
                "ar" => meta.artist = Some(value.to_string()),
                "al" => meta.album = Some(value.to_string()),
                "by" | "au" => meta.author = Some(value.to_string()),
                "offset" => {
                    if let Ok(v) = value.parse::<i64>() {
                        meta.offset_ms = v;
                    }
                }
                _ => {}
            }
        }
        rest = after;
    }
    (stamps, rest.trim().to_string())
}

/// Acepta `mm:ss`, `mm:ss.xx`, `mm:ss.xxx`, `mm:ss:xx` y `hh:mm:ss[.xx]`.
fn parse_timestamp(tag: &str) -> Option<i64> {
    let tag = tag.trim();
    if tag.is_empty() || !tag.starts_with(|c: char| c.is_ascii_digit()) {
        return None;
    }

    let (clock, frac) = match tag.split_once('.') {
        Some((clock, frac)) => (clock, Some(frac)),
        None => (tag, None),
    };

    // `mm:ss:xx` (centésimas con dos puntos) frente a `hh:mm:ss`.
    // Regla: con parte fraccionaria `.xxx` se interpreta `h:m:s`; sin ella,
    // tres partes son `m:s:cc` (variante habitual de LRC).
    let colon_parts: Vec<&str> = clock.split(':').collect();
    let (hours, minutes, seconds, colon_frac) = match colon_parts.as_slice() {
        [m, s] => (0, *m, *s, None),
        [h, m, s] if frac.is_some() => (parse_uint(h)?, *m, *s, None),
        [m, s, f] if f.len() <= 3 => (0, *m, *s, Some(*f)),
        _ => return None,
    };

    let millis = match (frac, colon_frac) {
        (Some(f), _) => frac_to_millis(f)?,
        (None, Some(f)) => frac_to_millis(f)?,
        (None, None) => 0,
    };

    let minutes: i64 = minutes.parse().ok()?;
    let seconds: i64 = seconds.parse().ok()?;
    if seconds >= 60 || (hours > 0 && minutes >= 60) {
        return None;
    }

    Some((hours * 3600 + minutes * 60 + seconds) * 1000 + millis)
}

fn parse_uint(value: &str) -> Option<i64> {
    value.parse::<i64>().ok().filter(|v| *v >= 0)
}

fn frac_to_millis(frac: &str) -> Option<i64> {
    if frac.is_empty() || !frac.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    match frac.len() {
        1 => Some(frac.parse::<i64>().ok()? * 100),
        2 => Some(frac.parse::<i64>().ok()? * 10),
        3 => Some(frac.parse::<i64>().ok()?),
        _ => {
            // Más de 3 dígitos: se recortan a milisegundos.
            let truncated: String = frac.chars().take(3).collect();
            Some(truncated.parse::<i64>().ok()?)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ms(ms: u64) -> Duration {
        Duration::from_millis(ms)
    }

    #[test]
    fn parses_basic_lrc() {
        let input = "\
[ti:From The Start]
[ar:Laufey]
[al:Bewitched]
[00:12.34]Don't you notice how
[00:15.00]I get quiet when there's no one else around?
[00:18.5]Me and you and awkward silence
";
        let lyrics = parse(input);
        assert!(lyrics.is_synced());
        assert_eq!(lyrics.meta().title.as_deref(), Some("From The Start"));
        assert_eq!(lyrics.meta().artist.as_deref(), Some("Laufey"));
        assert_eq!(lyrics.lines().len(), 3);
        assert_eq!(lyrics.lines()[0].time, ms(12_340));
        assert_eq!(lyrics.lines()[1].time, ms(15_000));
        assert_eq!(lyrics.lines()[2].time, ms(18_500));
    }

    #[test]
    fn multiple_timestamps_per_line() {
        let lyrics = parse("[00:01.00][00:05.00]Coro\n");
        assert_eq!(lyrics.lines().len(), 2);
        assert_eq!(lyrics.lines()[1].time, ms(5_000));
        assert_eq!(lyrics.lines()[1].text, "Coro");
    }

    #[test]
    fn sorts_out_of_order_lines() {
        let lyrics = parse("[00:10.00]B\n[00:02.00]A\n");
        assert_eq!(lyrics.lines()[0].text, "A");
        assert_eq!(lyrics.lines()[1].text, "B");
    }

    #[test]
    fn applies_offset_declared_anywhere() {
        let lyrics = parse("[00:10.00]Hola\n[offset:-500]\n");
        assert_eq!(lyrics.lines()[0].time, ms(9_500));
    }

    #[test]
    fn falls_back_to_plain_text() {
        let lyrics = parse("Primera línea\n\nSegunda línea\n[ar:Laufey]\n");
        assert!(!lyrics.is_synced());
        assert_eq!(lyrics.plain_lines(), &["Primera línea", "Segunda línea"]);
        assert_eq!(lyrics.meta().artist.as_deref(), Some("Laufey"));
        assert_eq!(lyrics.active_index(ms(5_000), 0), None);
    }

    #[test]
    fn active_line_semantics() {
        let lyrics = parse("[00:01.00]A\n[00:05.00]B\n[00:09.00]C\n");
        assert_eq!(lyrics.active_index(ms(0), 0), None);
        assert_eq!(lyrics.active_index(ms(1_000), 0), Some(0));
        assert_eq!(lyrics.active_index(ms(4_999), 0), Some(0));
        assert_eq!(lyrics.active_index(ms(5_000), 0), Some(1));
        assert_eq!(lyrics.active_index(ms(60_000), 0), Some(2));
    }

    #[test]
    fn user_offset_shifts_active_line() {
        let lyrics = parse("[00:10.00]A\n[00:20.00]B\n");
        assert_eq!(lyrics.active_index(ms(19_500), 0), Some(0));
        // Un desplazamiento positivo hace que la letra "vaya por delante".
        assert_eq!(lyrics.active_index(ms(19_500), 1_000), Some(1));
        assert_eq!(lyrics.active_index(ms(10_500), -1_000), None);
    }

    #[test]
    fn ignores_malformed_and_empty() {
        let lyrics = parse("[no:tag]\n[99:99.99]Inválida\n[00:03.00]\n[00:04.00]Válida\n");
        assert_eq!(lyrics.lines().len(), 1);
        assert_eq!(lyrics.lines()[0].text, "Válida");
    }

    #[test]
    fn supports_hours_and_colon_centiseconds() {
        let lyrics = parse("[01:02:03.50]Hora\n[00:07:25]Centésimas\n");
        let times: Vec<u64> = lyrics
            .lines()
            .iter()
            .map(|l| l.time.as_millis() as u64)
            .collect();
        assert!(
            times.contains(&3_723_500),
            "hora mal interpretada: {times:?}"
        );
        assert!(
            times.contains(&7_250),
            "centésimas mal interpretadas: {times:?}"
        );
    }

    #[test]
    fn empty_input_is_plain_and_empty() {
        let lyrics = parse("");
        assert!(!lyrics.is_synced());
        assert!(lyrics.is_empty());
    }
}
