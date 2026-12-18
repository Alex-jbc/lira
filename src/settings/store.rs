use std::cell::{Cell, RefCell};
use std::fs;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::Duration;

use crate::settings::Settings;
use crate::utils::paths;

struct Inner {
    path: PathBuf,
    data: RefCell<Settings>,
    save_scheduled: Cell<bool>,
}

/// Almacén de preferencias con guardado diferido y escritura atómica.
///
/// Es clonable: todas las copias comparten el mismo estado, lo que permite
/// pasarlo a los componentes de la interfaz sin duplicar datos.
#[derive(Clone)]
pub struct SettingsStore {
    inner: Rc<Inner>,
}

impl SettingsStore {
    /// Carga `settings.json`; si no existe o está corrupto, usa los valores
    /// por defecto y conserva el archivo original como `.bak`.
    pub fn load() -> Self {
        Self::load_from(paths::settings_file())
    }

    pub fn load_from(path: PathBuf) -> Self {
        let mut settings = match fs::read_to_string(&path) {
            Ok(raw) => match serde_json::from_str::<Settings>(&raw) {
                Ok(mut s) => {
                    s.sanitize();
                    s
                }
                Err(err) => {
                    log::warn!("settings.json inválido ({err}); se usan valores por defecto");
                    let _ = fs::copy(&path, path.with_extension("json.bak"));
                    Settings::default()
                }
            },
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => Settings::default(),
            Err(err) => {
                log::warn!("no se pudo leer {}: {err}", path.display());
                Settings::default()
            }
        };
        settings.sanitize();
        Self {
            inner: Rc::new(Inner {
                path,
                data: RefCell::new(settings),
                save_scheduled: Cell::new(false),
            }),
        }
    }

    pub fn get(&self) -> Settings {
        self.inner.data.borrow().clone()
    }

    pub fn path(&self) -> &Path {
        &self.inner.path
    }

    /// Modifica y programa el guardado (agrupando cambios rápidos).
    pub fn mutate(&self, f: impl FnOnce(&mut Settings)) {
        {
            let mut data = self.inner.data.borrow_mut();
            f(&mut data);
            data.sanitize();
        }
        self.schedule_save();
    }

    /// Reemplaza las preferencias sin programar guardado (tests y valores
    /// iniciales).
    pub fn replace(&self, settings: Settings) {
        let mut settings = settings;
        settings.sanitize();
        *self.inner.data.borrow_mut() = settings;
    }

    pub fn save_now(&self) -> std::io::Result<()> {
        let data = self.inner.data.borrow().clone();
        let path = self.inner.path.clone();
        atomic_write(&path, &serde_json::to_vec_pretty(&data)?)
    }

    fn schedule_save(&self) {
        if self.inner.save_scheduled.replace(true) {
            return;
        }
        let inner = self.inner.clone();
        glib::timeout_add_local_once(Duration::from_millis(600), move || {
            inner.save_scheduled.set(false);
            if let Err(err) = atomic_write(
                &inner.path,
                &serde_json::to_vec_pretty(&*inner.data.borrow()).unwrap_or_default(),
            ) {
                log::warn!("no se pudieron guardar las preferencias: {err}");
            }
        });
    }
}

fn atomic_write(path: &Path, contents: &[u8]) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let tmp = path.with_extension("json.tmp");
    fs::write(&tmp, contents)?;
    fs::rename(&tmp, path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::playlist::queue::RepeatMode;

    #[test]
    fn missing_file_yields_defaults() {
        let dir = tempfile::tempdir().unwrap();
        let store = SettingsStore::load_from(dir.path().join("settings.json"));
        assert_eq!(store.get(), Settings::default());
        assert_eq!(store.path(), dir.path().join("settings.json").as_path());
    }

    #[test]
    fn save_and_reload_roundtrip() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.json");
        let store = SettingsStore::load_from(path.clone());
        store.mutate(|s| {
            s.volume = 0.33;
            s.repeat = RepeatMode::One;
            s.library_folders = vec![PathBuf::from("/música")];
        });
        store.save_now().unwrap();

        let reloaded = SettingsStore::load_from(path);
        assert_eq!(reloaded.get().volume, 0.33);
        assert_eq!(reloaded.get().repeat, RepeatMode::One);
        assert_eq!(
            reloaded.get().library_folders,
            vec![PathBuf::from("/música")]
        );
    }

    #[test]
    fn overwrites_settings_with_native_music_paths() {
        let dir = tempfile::tempdir().unwrap();
        let config = dir.path().join("settings.json");
        let store = SettingsStore::load_from(config.clone());
        store.save_now().unwrap();
        let music = dir.path().join("Música y más");
        let track = music.join("Canción #1 (100%).mp3");
        store.replace(Settings {
            library_folders: vec![music.clone()],
            queue_paths: vec![track.clone()],
            queue_index: Some(0),
            ..Settings::default()
        });
        store.save_now().unwrap();
        let restored = SettingsStore::load_from(config).get();
        assert_eq!(restored.library_folders, [music]);
        assert_eq!(restored.queue_paths, [track]);
        assert_eq!(restored.queue_index, Some(0));
    }

    #[test]
    fn corrupt_file_falls_back_and_keeps_backup() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.json");
        fs::write(&path, b"{ no json").unwrap();
        let store = SettingsStore::load_from(path.clone());
        assert_eq!(store.get(), Settings::default());
        assert!(path.with_extension("json.bak").exists());
    }
}
