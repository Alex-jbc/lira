//! Cliente mínimo de LRCLIB. Solo se usa cuando el usuario activa la búsqueda
//! en línea; la respuesta se guarda en la caché local.

use soup::prelude::*;

use crate::library::model::Track;

const GET: &str = "https://lrclib.net/api/get";
const SEARCH: &str = "https://lrclib.net/api/search";

pub async fn fetch(track: &Track) -> Result<String, String> {
    let session = soup::Session::new();
    session.set_timeout(10);
    log::debug!("LRCLIB: consultando {}", get_url(track));

    // Primero la consulta exacta. El álbum vacío se omite: LRCLIB responde 400
    // si se envía `album_name` vacío.
    let (status, bytes) = request(&session, &get_url(track)).await?;
    log::debug!("LRCLIB: GET respondió {status}");
    if status == 200 {
        let value: serde_json::Value =
            serde_json::from_slice(bytes.as_ref()).map_err(|err| err.to_string())?;
        if let Some(text) = extract_lyrics(&value) {
            return Ok(text);
        }
    }

    // Si no hay coincidencia exacta (por ejemplo, álbum sin etiquetar), la
    // búsqueda por título y artista suele encontrar la misma canción.
    let (status, bytes) = request(&session, &search_url(track)).await?;
    if status != 200 {
        return Err(format!("LRCLIB respondió {status}"));
    }
    let value: serde_json::Value =
        serde_json::from_slice(bytes.as_ref()).map_err(|err| err.to_string())?;
    extract_lyrics(&value).ok_or_else(|| "LRCLIB no tiene letra para esta pista".to_string())
}

async fn request(session: &soup::Session, url: &str) -> Result<(u32, glib::Bytes), String> {
    let message = soup::Message::new("GET", url).map_err(|err| err.to_string())?;
    if let Some(headers) = message.request_headers() {
        headers.append(
            "User-Agent",
            concat!(
                "Lira/",
                env!("CARGO_PKG_VERSION"),
                " (",
                env!("CARGO_PKG_REPOSITORY"),
                ")"
            ),
        );
        headers.append("Accept", "application/json");
    }
    let bytes = session
        .send_and_read_future(&message, glib::Priority::DEFAULT)
        .await
        .map_err(|err| err.to_string())?;
    Ok((message.status_code(), bytes))
}

fn get_url(track: &Track) -> String {
    let mut params = vec![
        format!("artist_name={}", encode(&track.artist)),
        format!("track_name={}", encode(&track.title)),
    ];
    if !track.album.trim().is_empty() {
        params.push(format!("album_name={}", encode(&track.album)));
    }
    if let Some(duration) = track.duration {
        params.push(format!("duration={}", duration.as_secs()));
    }
    format!("{GET}?{}", params.join("&"))
}

fn search_url(track: &Track) -> String {
    format!(
        "{SEARCH}?track_name={}&artist_name={}",
        encode(&track.title),
        encode(&track.artist)
    )
}

fn extract_lyrics(value: &serde_json::Value) -> Option<String> {
    match value {
        serde_json::Value::Array(items) => {
            // En los resultados de búsqueda se prefiere la primera variante
            // sincronizada aunque otra anterior solo tenga texto plano.
            items
                .iter()
                .find_map(|item| text_field(item, "syncedLyrics"))
                .or_else(|| items.iter().find_map(extract_lyrics))
        }
        serde_json::Value::Object(_) => {
            text_field(value, "syncedLyrics").or_else(|| text_field(value, "plainLyrics"))
        }
        _ => None,
    }
}

fn text_field(value: &serde_json::Value, key: &str) -> Option<String> {
    value
        .get(key)
        .and_then(|value| value.as_str())
        .filter(|text| !text.trim().is_empty())
        .map(str::to_owned)
}

/// Codificación mínima para valores de consulta; evita añadir una dependencia
/// solo para percent-encoding.
fn encode(value: &str) -> String {
    let mut encoded = String::with_capacity(value.len());
    for byte in value.as_bytes() {
        match *byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                encoded.push(*byte as char);
            }
            b' ' => encoded.push('+'),
            _ => encoded.push_str(&format!("%{byte:02X}")),
        }
    }
    encoded
}

#[cfg(test)]
mod tests {
    use super::*;

    fn track() -> Track {
        let mut track = Track::from_path(std::path::Path::new("/música/tema.mp3"));
        track.artist = "Creepy Nuts".into();
        track.title = "Bling-Bang-Bang-Born".into();
        track.duration = Some(std::time::Duration::from_secs(172));
        track
    }

    #[test]
    fn encodes_spaces_and_unicode() {
        assert_eq!(encode("Laufey - From The Start"), "Laufey+-+From+The+Start");
        assert_eq!(encode("canción"), "canci%C3%B3n");
        assert_eq!(encode("a/b?c"), "a%2Fb%3Fc");
    }

    #[test]
    fn omits_empty_album_from_exact_query() {
        let url = get_url(&track());
        assert!(!url.contains("album_name"));
        assert!(url.contains("duration=172"));
        assert!(url.contains("track_name=Bling-Bang-Bang-Born"));
    }

    #[test]
    fn extracts_synced_then_plain_from_search_results() {
        let value: serde_json::Value = serde_json::from_str(
            r#"[
                {"plainLyrics": "solo texto", "syncedLyrics": null},
                {"syncedLyrics": "[00:01.00]Hola", "plainLyrics": "Hola"}
            ]"#,
        )
        .unwrap();
        assert_eq!(extract_lyrics(&value).unwrap(), "[00:01.00]Hola");
    }
}
