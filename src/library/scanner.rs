//! Escáner incremental de carpetas musicales.
//!
//! Recorre las carpetas configuradas, lee metadatos y carátulas con `lofty`,
//! y guarda el resultado en SQLite. Los archivos sin cambios (mismo tamaño y
//! fecha) se reutilizan sin volver a leerlos. Se ejecuta fuera del hilo GTK.

use std::collections::{HashMap, HashSet};
use std::fs;
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use lofty::picture::MimeType;
use lofty::prelude::*;

use crate::library::db::{FileStamp, LibraryDb};
use crate::library::model::Track;
use crate::utils::paths;

pub(crate) const AUDIO_EXTENSIONS: &[&str] = &[
    "mp3", "flac", "ogg", "oga", "opus", "wav", "m4a", "m4b", "mp4", "aac", "webm",
];

const MAX_DEPTH: usize = 32;

#[derive(Debug)]
pub struct ScanSummary {
    pub tracks: Vec<Track>,
    pub added: usize,
    pub updated: usize,
    pub removed: usize,
    pub skipped: usize,
}

/// Indexa `folders` en la base de datos indicada. No toca la interfaz.
pub fn scan(db_path: &Path, folders: &[PathBuf]) -> Result<ScanSummary> {
    let mut db = LibraryDb::open(db_path)?;
    let existing: HashMap<PathBuf, (Track, FileStamp)> = db
        .load()?
        .into_iter()
        .map(|(track, stamp)| (track.path.clone(), (track, stamp)))
        .collect();

    let mut files = Vec::new();
    for folder in folders {
        if folder.is_dir() {
            collect_audio_files(folder, &mut files, 0);
        } else {
            log::warn!("carpeta de biblioteca inaccesible: {}", folder.display());
        }
    }
    files.sort();
    files.dedup();

    let mut seen = HashSet::new();
    let mut tracks = Vec::with_capacity(files.len());
    let mut added = 0;
    let mut updated = 0;
    let mut skipped = 0;

    for path in files {
        seen.insert(path.clone());
        let metadata = match fs::metadata(&path) {
            Ok(metadata) => metadata,
            Err(err) => {
                log::warn!("no se pudo leer {}: {err}", path.display());
                skipped += 1;
                continue;
            }
        };
        let Some(stamp) = FileStamp::from_metadata(&metadata) else {
            skipped += 1;
            continue;
        };

        if let Some((track, old_stamp)) = existing.get(&path)
            && *old_stamp == stamp
            && track.cover_path.as_ref().is_none_or(|cover| cover.exists())
        {
            tracks.push(track.clone());
            continue;
        }

        match read_track(&path) {
            Ok(mut track) => {
                log::debug!("reindexando {}", path.display());
                match db.upsert(&track, stamp) {
                    Ok(id) => {
                        track.id = id;
                        if existing.contains_key(&path) {
                            updated += 1;
                        } else {
                            added += 1;
                        }
                        tracks.push(track);
                    }
                    Err(err) => {
                        log::warn!("no se pudo indexar {}: {err}", path.display());
                        skipped += 1;
                    }
                }
            }
            Err(err) => {
                log::warn!("metadatos ilegibles en {}: {err}", path.display());
                skipped += 1;
            }
        }
    }

    // Pistas que ya no existen en disco (movidas o borradas).
    let mut removed = 0;
    for path in existing.keys() {
        if !seen.contains(path) && !path.exists() {
            db.delete(path)?;
            removed += 1;
        }
    }

    tracks.sort_by(|a, b| {
        a.artist
            .to_lowercase()
            .cmp(&b.artist.to_lowercase())
            .then_with(|| a.album.to_lowercase().cmp(&b.album.to_lowercase()))
            .then_with(|| a.track_no.cmp(&b.track_no))
            .then_with(|| a.title.to_lowercase().cmp(&b.title.to_lowercase()))
    });

    Ok(ScanSummary {
        tracks,
        added,
        updated,
        removed,
        skipped,
    })
}

/// Devuelve los archivos de audio compatibles de una carpeta, recursivamente.
/// Se usa al abrir una carpeta completa y comparte las mismas reglas que el
/// escáner: sin enlaces simbólicos ni carpetas ocultas.
pub fn audio_files(folder: &Path) -> Vec<PathBuf> {
    let mut files = Vec::new();
    if folder.is_dir() {
        collect_audio_files(folder, &mut files, 0);
    }
    files.sort();
    files.dedup();
    files
}

fn collect_audio_files(dir: &Path, files: &mut Vec<PathBuf>, depth: usize) {
    if depth > MAX_DEPTH {
        return;
    }
    let Ok(entries) = fs::read_dir(dir) else {
        log::warn!("no se pudo listar {}", dir.display());
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let Ok(file_type) = entry.file_type() else {
            continue;
        };
        if file_type.is_symlink() {
            // Evita bucles y rutas fuera de las carpetas autorizadas.
            continue;
        }
        if file_type.is_dir() {
            #[cfg(windows)]
            {
                use std::os::windows::fs::MetadataExt;
                // Las uniones NTFS (junctions) también pueden formar ciclos.
                const HIDDEN: u32 = 0x2;
                const REPARSE_POINT: u32 = 0x400;
                let Ok(metadata) = entry.metadata() else {
                    continue;
                };
                let flags = metadata.file_attributes();
                // OneDrive también usa puntos de reanálisis para carpetas normales.
                if flags & HIDDEN != 0
                    || (flags & REPARSE_POINT != 0 && fs::read_link(&path).is_ok())
                {
                    continue;
                }
            }
            if entry.file_name().to_string_lossy().starts_with('.') {
                continue;
            }
            collect_audio_files(&path, files, depth + 1);
        } else if file_type.is_file() && is_audio_file(&path) {
            files.push(path);
        }
    }
}

/// Lee los metadatos de un archivo suelto (sin indexarlo en la biblioteca).
pub fn track_from_file(path: &Path) -> Result<Track> {
    read_track(path)
}

fn is_audio_file(path: &Path) -> bool {
    path.extension()
        .map(|ext| ext.to_string_lossy().to_ascii_lowercase())
        .is_some_and(|ext| AUDIO_EXTENSIONS.contains(&ext.as_str()))
}

fn read_track(path: &Path) -> Result<Track> {
    let tagged = lofty::read_from_path(path)
        .with_context(|| format!("no se pudieron leer los metadatos de {}", path.display()))?;
    let mut track = Track::from_path(path);

    if let Some(tag) = tagged.primary_tag().or_else(|| tagged.first_tag()) {
        if let Some(title) = tag.title() {
            let title = title.trim();
            if !title.is_empty() {
                track.title = title.to_string();
            }
        }
        if let Some(artist) = tag.artist() {
            track.artist = artist.trim().to_string();
        }
        if let Some(album) = tag.album() {
            track.album = album.trim().to_string();
        }
        track.track_no = tag.track();
        track.cover_path = write_cover(tag);
    }

    let duration = tagged.properties().duration();
    if !duration.is_zero() {
        track.duration = Some(duration);
    }
    Ok(track)
}

/// Guarda la primera imagen incrustada en la caché y devuelve su ruta.
/// El nombre se deriva del contenido para que varias pistas del mismo álbum
/// compartan una sola carátula.
fn write_cover(tag: &lofty::tag::Tag) -> Option<PathBuf> {
    let picture = tag.pictures().first()?;
    let data = picture.data();
    if data.is_empty() {
        return None;
    }
    let extension = match picture.mime_type() {
        Some(MimeType::Png) => "png",
        Some(MimeType::Jpeg) => "jpg",
        Some(MimeType::Gif) => "gif",
        Some(MimeType::Bmp) => "bmp",
        Some(MimeType::Tiff) => "tiff",
        _ => sniff_extension(data),
    };

    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    data.hash(&mut hasher);
    let name = format!("{:016x}.{extension}", hasher.finish());

    let dir = paths::cache_dir().join("covers");
    if let Err(err) = fs::create_dir_all(&dir) {
        log::warn!("no se pudo crear la caché de carátulas: {err}");
        return None;
    }
    let file = dir.join(name);
    if !file.exists()
        && let Err(err) = fs::write(&file, data)
    {
        log::warn!("no se pudo guardar la carátula: {err}");
        return None;
    }
    Some(file)
}

fn sniff_extension(data: &[u8]) -> &'static str {
    if data.starts_with(&[0xFF, 0xD8, 0xFF]) {
        "jpg"
    } else if data.starts_with(b"\x89PNG\r\n\x1a\n") {
        "png"
    } else if data.starts_with(b"GIF8") {
        "gif"
    } else if data.starts_with(b"BM") {
        "bmp"
    } else {
        "img"
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_audio_extensions_case_insensitively() {
        assert!(is_audio_file(Path::new("/música/uno.MP3")));
        assert!(is_audio_file(Path::new("/música/uno.flac")));
        assert!(is_audio_file(Path::new("/música/uno.opus")));
        assert!(!is_audio_file(Path::new("/música/portada.jpg")));
        assert!(!is_audio_file(Path::new("/música/README")));
    }

    #[test]
    fn sniffs_common_cover_formats() {
        assert_eq!(sniff_extension(&[0xFF, 0xD8, 0xFF, 0xE0]), "jpg");
        assert_eq!(sniff_extension(b"\x89PNG\r\n\x1a\n"), "png");
        assert_eq!(sniff_extension(b"GIF89a"), "gif");
        assert_eq!(sniff_extension(b"BM...."), "bmp");
        assert_eq!(sniff_extension(b"????"), "img");
    }

    #[test]
    fn collects_audio_from_folder_recursively_and_skips_hidden() {
        let dir = tempfile::tempdir().unwrap();
        let nested = dir.path().join("sub");
        let hidden = dir.path().join(".oculta");
        std::fs::create_dir_all(&nested).unwrap();
        std::fs::create_dir_all(&hidden).unwrap();
        std::fs::write(dir.path().join("uno.MP3"), b"x").unwrap();
        std::fs::write(dir.path().join("portada.jpg"), b"x").unwrap();
        std::fs::write(nested.join("dos.flac"), b"x").unwrap();
        std::fs::write(hidden.join("tres.ogg"), b"x").unwrap();

        let files = audio_files(dir.path());
        assert_eq!(files.len(), 2);
        assert!(files.iter().any(|p| p.ends_with("uno.MP3")));
        assert!(files.iter().any(|p| p.ends_with("dos.flac")));
    }
}
