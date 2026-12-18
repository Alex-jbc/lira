use std::path::PathBuf;

/// La cola y las carpetas contienen rutas locales a este equipo.
#[cfg(windows)]
fn local_dir() -> PathBuf {
    std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .unwrap_or_else(glib::user_data_dir)
        .join("Lira")
}

pub fn config_dir() -> PathBuf {
    #[cfg(windows)]
    return local_dir();
    #[cfg(not(windows))]
    glib::user_config_dir().join("lira")
}

/// Directorio de datos persistentes (biblioteca, caché de letras).
pub fn data_dir() -> PathBuf {
    #[cfg(windows)]
    return local_dir();
    #[cfg(not(windows))]
    glib::user_data_dir().join("lira")
}

/// Directorio de caché (portadas, carátulas descargadas).
pub fn cache_dir() -> PathBuf {
    #[cfg(windows)]
    return local_dir().join("cache");
    #[cfg(not(windows))]
    glib::user_cache_dir().join("lira")
}

pub fn settings_file() -> PathBuf {
    config_dir().join("settings.json")
}

pub fn library_db() -> PathBuf {
    data_dir().join("library.db")
}

pub fn lyrics_cache_dir() -> PathBuf {
    data_dir().join("lyrics")
}
