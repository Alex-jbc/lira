//! Modelos de la biblioteca musical. Sin dependencias de GTK.

use std::path::{Path, PathBuf};
use std::time::Duration;

/// Una pista reproducible.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Track {
    /// Clave primaria en SQLite; `0` mientras no está persistida.
    pub id: i64,
    pub path: PathBuf,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub duration: Option<Duration>,
    pub track_no: Option<u32>,
    /// Carátula extraída a la caché, si el archivo tenía una incrustada.
    pub cover_path: Option<PathBuf>,
    /// Favorito del usuario; se conserva al volver a escanear.
    pub favorite: bool,
}

impl Track {
    /// Pista mínima a partir de la ruta; los metadatos llegan del escáner.
    pub fn from_path(path: &Path) -> Self {
        Self {
            id: 0,
            path: path.to_path_buf(),
            title: path
                .file_stem()
                .map(|s| s.to_string_lossy().to_string())
                .unwrap_or_else(|| path.to_string_lossy().to_string()),
            artist: String::new(),
            album: String::new(),
            duration: None,
            track_no: None,
            cover_path: None,
            favorite: false,
        }
    }

    pub fn artist_or_default(&self) -> &str {
        if self.artist.trim().is_empty() {
            "Artista desconocido"
        } else {
            &self.artist
        }
    }

    pub fn album_or_default(&self) -> &str {
        if self.album.trim().is_empty() {
            "Álbum desconocido"
        } else {
            &self.album
        }
    }

    pub fn subtitle(&self) -> String {
        format!("{} · {}", self.artist_or_default(), self.album_or_default())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn track_from_path_uses_stem() {
        let t = Track::from_path(Path::new("/música/01 - Canción.flac"));
        assert_eq!(t.title, "01 - Canción");
        assert_eq!(t.artist_or_default(), "Artista desconocido");
        assert_eq!(t.album_or_default(), "Álbum desconocido");
    }

    #[test]
    fn subtitle_combines_artist_and_album() {
        let mut t = Track::from_path(Path::new("/x.mp3"));
        t.artist = "Laufey".into();
        t.album = "Bewitched".into();
        assert_eq!(t.subtitle(), "Laufey · Bewitched");
    }
}
