//! Persistencia de la biblioteca en SQLite.
//!
//! El escáner abre una conexión propia en su hilo; la interfaz nunca comparte
//! la conexión. Las rutas se guardan tal cual para poder abrir el archivo con
//! GStreamer sin indirecciones.

use std::path::{Path, PathBuf};
use std::time::Duration;

use anyhow::{Context, Result};
use rusqlite::{Connection, params};

use crate::library::model::Track;

/// Sello de un archivo para el escaneo incremental.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FileStamp {
    /// Segundos desde la época Unix.
    pub mtime: i64,
    pub size: u64,
}

impl FileStamp {
    pub fn from_metadata(metadata: &std::fs::Metadata) -> Option<Self> {
        let mtime = metadata
            .modified()
            .ok()?
            .duration_since(std::time::UNIX_EPOCH)
            .ok()?
            .as_secs() as i64;
        Some(Self {
            mtime,
            size: metadata.len(),
        })
    }
}

pub struct LibraryDb {
    conn: Connection,
}

impl LibraryDb {
    pub fn open(path: &Path) -> Result<Self> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)
                .with_context(|| format!("no se pudo crear {}", parent.display()))?;
        }
        let conn = Connection::open(path)
            .with_context(|| format!("no se pudo abrir {}", path.display()))?;
        conn.execute_batch(
            "PRAGMA journal_mode = WAL;
             CREATE TABLE IF NOT EXISTS tracks (
                 id          INTEGER PRIMARY KEY,
                 path        TEXT NOT NULL UNIQUE,
                 title       TEXT NOT NULL,
                 artist      TEXT NOT NULL DEFAULT '',
                 album       TEXT NOT NULL DEFAULT '',
                 duration_ms INTEGER,
                 track_no    INTEGER,
                 cover_path  TEXT,
                 favorite    INTEGER NOT NULL DEFAULT 0,
                 mtime       INTEGER NOT NULL,
                 size        INTEGER NOT NULL,
                 added_at    INTEGER NOT NULL DEFAULT 0
             );
             CREATE INDEX IF NOT EXISTS tracks_artist ON tracks(artist);
             CREATE INDEX IF NOT EXISTS tracks_album ON tracks(album);",
        )
        .context("no se pudo crear el esquema de la biblioteca")?;
        // Migración para bibliotecas creadas antes de los favoritos.
        let _ = conn.execute(
            "ALTER TABLE tracks ADD COLUMN favorite INTEGER NOT NULL DEFAULT 0",
            [],
        );
        Ok(Self { conn })
    }

    /// Carga todas las pistas junto con el sello que tenían al indexarse.
    pub fn load(&self) -> Result<Vec<(Track, FileStamp)>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, path, title, artist, album, duration_ms, track_no,
                    cover_path, favorite, mtime, size
             FROM tracks
             ORDER BY artist COLLATE NOCASE,
                      album COLLATE NOCASE,
                      COALESCE(track_no, 9999),
                      title COLLATE NOCASE",
        )?;
        let rows = stmt.query_map([], |row| {
            let duration_ms: Option<i64> = row.get(5)?;
            let track = Track {
                id: row.get(0)?,
                path: PathBuf::from(row.get::<_, String>(1)?),
                title: row.get(2)?,
                artist: row.get(3)?,
                album: row.get(4)?,
                duration: duration_ms.map(|ms| Duration::from_millis(ms.max(0) as u64)),
                track_no: row.get::<_, Option<u32>>(6)?,
                cover_path: row.get::<_, Option<String>>(7)?.map(PathBuf::from),
                favorite: row.get::<_, i64>(8)? != 0,
            };

            let stamp = FileStamp {
                mtime: row.get(9)?,
                size: row.get::<_, i64>(10)?.max(0) as u64,
            };
            Ok((track, stamp))
        })?;
        rows.collect::<rusqlite::Result<Vec<_>>>()
            .context("no se pudo leer la biblioteca")
    }

    pub fn upsert(&mut self, track: &Track, stamp: FileStamp) -> Result<i64> {
        let duration_ms = track.duration.map(|d| d.as_millis() as i64);
        let cover = track
            .cover_path
            .as_ref()
            .map(|path| path.to_string_lossy().into_owned());
        let id = self
            .conn
            .query_row(
                "INSERT INTO tracks
                     (path, title, artist, album, duration_ms, track_no,
                      cover_path, mtime, size, added_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, strftime('%s','now'))
                 ON CONFLICT(path) DO UPDATE SET
                     title       = excluded.title,
                     artist      = excluded.artist,
                     album       = excluded.album,
                     duration_ms = excluded.duration_ms,
                     track_no    = excluded.track_no,
                     cover_path  = excluded.cover_path,
                     mtime       = excluded.mtime,
                     size        = excluded.size
                 RETURNING id",
                params![
                    track.path.to_string_lossy(),
                    track.title,
                    track.artist,
                    track.album,
                    duration_ms,
                    track.track_no,
                    cover,
                    stamp.mtime,
                    stamp.size as i64,
                ],
                |row| row.get(0),
            )
            .context("no se pudo guardar la pista")?;
        Ok(id)
    }

    /// Guarda el estado de favorito sin alterar el resto de metadatos.
    pub fn set_favorite(&self, path: &Path, favorite: bool) -> Result<()> {
        self.conn
            .execute(
                "UPDATE tracks SET favorite = ?1 WHERE path = ?2",
                params![i64::from(favorite), path.to_string_lossy()],
            )
            .context("no se pudo guardar el favorito")?;
        Ok(())
    }

    pub fn delete(&self, path: &Path) -> Result<()> {
        self.conn
            .execute(
                "DELETE FROM tracks WHERE path = ?1",
                params![path.to_string_lossy()],
            )
            .context("no se pudo eliminar la pista")?;
        Ok(())
    }

    #[cfg(test)]
    pub fn count(&self) -> Result<usize> {
        let count: i64 = self
            .conn
            .query_row("SELECT COUNT(*) FROM tracks", [], |row| row.get(0))?;
        Ok(count as usize)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::library::model::Track;

    fn temp_db() -> (tempfile::TempDir, LibraryDb) {
        let dir = tempfile::tempdir().unwrap();
        let db = LibraryDb::open(&dir.path().join("library.db")).unwrap();
        (dir, db)
    }

    #[test]
    fn inserts_and_loads_tracks() {
        let (_dir, mut db) = temp_db();
        let mut track = Track::from_path(Path::new("/música/uno.flac"));
        track.artist = "Laufey".into();
        track.album = "Bewitched".into();
        track.duration = Some(Duration::from_secs(182));
        track.track_no = Some(3);

        let id = db
            .upsert(
                &track,
                FileStamp {
                    mtime: 10,
                    size: 20,
                },
            )
            .unwrap();
        assert!(id > 0);

        let loaded = db.load().unwrap();
        assert_eq!(loaded.len(), 1);
        let (stored, stamp) = &loaded[0];
        assert_eq!(stored.id, id);
        assert_eq!(stored.title, "uno");
        assert_eq!(stored.artist, "Laufey");
        assert_eq!(stored.duration, Some(Duration::from_secs(182)));
        assert_eq!(
            *stamp,
            FileStamp {
                mtime: 10,
                size: 20
            }
        );
    }

    #[test]
    fn upsert_updates_existing_path() {
        let (_dir, mut db) = temp_db();
        let mut track = Track::from_path(Path::new("/música/uno.mp3"));
        let id = db.upsert(&track, FileStamp { mtime: 1, size: 2 }).unwrap();
        track.title = "Otro título".into();
        track.artist = "Otro artista".into();
        let same_id = db.upsert(&track, FileStamp { mtime: 3, size: 4 }).unwrap();
        assert_eq!(id, same_id);
        assert_eq!(db.count().unwrap(), 1);
        let loaded = db.load().unwrap();
        assert_eq!(loaded[0].0.title, "Otro título");
        assert_eq!(loaded[0].1, FileStamp { mtime: 3, size: 4 });
    }

    #[test]
    fn favorites_survive_rescans() {
        let (_dir, mut db) = temp_db();
        let track = Track::from_path(Path::new("/música/favorita.mp3"));
        db.upsert(&track, FileStamp { mtime: 1, size: 1 }).unwrap();
        db.set_favorite(&track.path, true).unwrap();
        assert!(db.load().unwrap()[0].0.favorite);

        // Un escaneo posterior no debe borrar el favorito.
        db.upsert(&track, FileStamp { mtime: 2, size: 2 }).unwrap();
        assert!(db.load().unwrap()[0].0.favorite);

        db.set_favorite(&track.path, false).unwrap();
        assert!(!db.load().unwrap()[0].0.favorite);
    }

    #[test]
    fn deletes_by_path() {
        let (_dir, mut db) = temp_db();
        let track = Track::from_path(Path::new("/música/borrar.ogg"));
        db.upsert(&track, FileStamp { mtime: 0, size: 0 }).unwrap();
        db.delete(&track.path).unwrap();
        assert_eq!(db.count().unwrap(), 0);
    }
}
