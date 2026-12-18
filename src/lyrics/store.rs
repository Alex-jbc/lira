//! Local, cache and LRCLIB lookup for synced lyrics.

use std::hash::{Hash, Hasher};
use std::path::PathBuf;

use crate::library::model::Track;
use crate::lyrics::lrc::{Lyrics, parse};
use crate::lyrics::lrclib;
use crate::utils::paths;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LyricsSource {
    Local,
    Cache,
    Online,
}

impl LyricsSource {
    pub fn label(self) -> &'static str {
        match self {
            Self::Local => "LRC local",
            Self::Cache => "Caché local",
            Self::Online => "LRCLIB",
        }
    }
}

#[derive(Clone, Debug)]
pub struct LoadedLyrics {
    pub lyrics: Lyrics,
    pub source: LyricsSource,
}

/// Busca un `.lrc` junto al archivo de audio. No recorre otras carpetas.
pub fn local_text(track: &Track) -> Option<(String, PathBuf)> {
    let parent = track.path.parent()?;
    let stem = track.path.file_stem()?.to_string_lossy();
    for extension in ["lrc", "LRC"] {
        let candidate = parent.join(format!("{stem}.{extension}"));
        if candidate.is_file()
            && let Ok(text) = std::fs::read_to_string(&candidate)
        {
            return Some((text, candidate));
        }
    }
    None
}

/// Ruta determinista de la caché a partir de los metadatos de la pista.
pub fn cache_path(track: &Track) -> PathBuf {
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    track.artist.to_lowercase().hash(&mut hasher);
    track.title.to_lowercase().hash(&mut hasher);
    track.album.to_lowercase().hash(&mut hasher);
    paths::lyrics_cache_dir().join(format!("{:016x}.lrc", hasher.finish()))
}

pub fn cached_text(track: &Track) -> Option<String> {
    let path = cache_path(track);
    if !path.is_file() {
        return None;
    }
    std::fs::read_to_string(path).ok()
}

pub fn save_cache(track: &Track, text: &str) -> std::io::Result<()> {
    let path = cache_path(track);
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    // Escritura atómica para no dejar una letra a medias si se cierra la app.
    let temporary = path.with_extension("lrc.part");
    std::fs::write(&temporary, text)?;
    std::fs::rename(temporary, path)
}

fn parsed(text: &str) -> Option<Lyrics> {
    let lyrics = parse(text);
    if lyrics.is_empty() {
        None
    } else {
        Some(lyrics)
    }
}

/// Carga primero el archivo local, después la caché y solo si se permite,
/// consulta LRCLIB. La red no bloquea el hilo de GTK.
pub async fn load(track: &Track, online: bool) -> Result<Option<LoadedLyrics>, String> {
    log::info!(
        "letras: cargando «{}» de «{}» (online={online})",
        track.title,
        track.artist
    );
    if let Some((text, _)) = local_text(track)
        && let Some(lyrics) = parsed(&text)
    {
        log::info!("letras: usando LRC local");
        return Ok(Some(LoadedLyrics {
            lyrics,
            source: LyricsSource::Local,
        }));
    }
    if let Some(text) = cached_text(track)
        && let Some(lyrics) = parsed(&text)
    {
        log::info!("letras: usando caché");
        return Ok(Some(LoadedLyrics {
            lyrics,
            source: LyricsSource::Cache,
        }));
    }
    if !online {
        log::info!("letras: sin red por preferencia");
        return Ok(None);
    }
    log::info!("letras: consultando LRCLIB");
    match lrclib::fetch(track).await {
        Ok(text) => {
            if let Err(err) = save_cache(track, &text) {
                log::warn!("no se pudo guardar la letra en caché: {err}");
            }
            Ok(parsed(&text).map(|lyrics| LoadedLyrics {
                lyrics,
                source: LyricsSource::Online,
            }))
        }
        Err(err) => {
            log::debug!("LRCLIB: {err}");
            Ok(None)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn track() -> Track {
        let mut track = Track::from_path(std::path::Path::new("/música/artista - canción.mp3"));
        track.artist = "Artista".into();
        track.title = "Canción".into();
        track.album = "Álbum".into();
        track
    }

    #[test]
    fn cache_path_is_stable_and_safe() {
        let a = cache_path(&track());
        let b = cache_path(&track());
        assert_eq!(a, b);
        assert_eq!(a.extension().unwrap(), "lrc");
        assert_eq!(a.parent().unwrap(), paths::lyrics_cache_dir());
    }

    #[test]
    fn finds_lrc_next_to_audio() {
        let dir = tempfile::tempdir().unwrap();
        let audio = dir.path().join("tema.mp3");
        std::fs::write(&audio, b"no es audio").unwrap();
        std::fs::write(dir.path().join("tema.lrc"), "[00:01.00]Hola\n").unwrap();
        let track = Track::from_path(&audio);
        let (text, path) = local_text(&track).unwrap();
        assert!(text.contains("Hola"));
        assert_eq!(path, dir.path().join("tema.lrc"));
    }

    #[test]
    fn empty_text_is_not_lyrics() {
        assert!(parsed("").is_none());
        assert!(parsed("   \n\n").is_none());
        assert!(parsed("[00:01.00]Hola\n").is_some());
    }
}
