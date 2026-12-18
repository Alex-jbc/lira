//! Preferencias del usuario: estructura, valores por defecto y persistencia.

pub mod store;

pub use store::SettingsStore;

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::playlist::queue::RepeatMode;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ThemeMode {
    #[default]
    System,
    Light,
    Dark,
}

impl ThemeMode {
    pub const ALL: [Self; 3] = [Self::System, Self::Light, Self::Dark];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::System => "system",
            Self::Light => "light",
            Self::Dark => "dark",
        }
    }

    pub fn from_key(value: &str) -> Option<Self> {
        match value {
            "system" => Some(Self::System),
            "light" => Some(Self::Light),
            "dark" => Some(Self::Dark),
            _ => None,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::System => "Sistema",
            Self::Light => "Claro",
            Self::Dark => "Oscuro",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LibrarySort {
    #[default]
    Artist,
    Title,
    Album,
    Duration,
}

impl LibrarySort {
    pub const ALL: [Self; 4] = [Self::Artist, Self::Title, Self::Album, Self::Duration];

    pub fn label(self) -> &'static str {
        match self {
            Self::Artist => "Artista",
            Self::Title => "Título",
            Self::Album => "Álbum",
            Self::Duration => "Duración",
        }
    }

    pub fn from_index(index: u32) -> Self {
        Self::ALL.get(index as usize).copied().unwrap_or_default()
    }

    pub fn index(self) -> u32 {
        Self::ALL.iter().position(|mode| *mode == self).unwrap_or(0) as u32
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub volume: f64,
    pub muted: bool,
    pub shuffle: bool,
    pub repeat: RepeatMode,
    pub theme: ThemeMode,
    /// Color de acento derivado de la portada.
    pub dynamic_color: bool,
    /// Permite consultar LRCLIB cuando no hay letra local.
    pub lyrics_online: bool,
    pub show_lyrics: bool,
    pub window_width: i32,
    pub window_height: i32,
    pub library_folders: Vec<PathBuf>,
    /// Segundos por vuelta de la portada. `0` desactiva el giro.
    pub rotation_secs: u32,
    /// Últimas pistas de la cola, para restaurarla al arrancar.
    pub queue_paths: Vec<PathBuf>,
    pub queue_index: Option<usize>,
    /// Orden de la biblioteca en la pestaña Relacionado.
    pub library_sort: LibrarySort,
    /// Corrección manual del desfase de letras en milisegundos.
    pub lyrics_offset_ms: i64,
    /// Fondo translúcido en el zen de ventana y en el modo widget.
    pub translucent: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            volume: 1.0,
            muted: false,
            shuffle: false,
            repeat: RepeatMode::Off,
            theme: ThemeMode::System,
            dynamic_color: true,
            lyrics_online: true,
            show_lyrics: false,
            window_width: 1100,
            window_height: 720,
            library_folders: Vec::new(),
            rotation_secs: 20,
            queue_paths: Vec::new(),
            queue_index: None,
            library_sort: LibrarySort::Artist,
            lyrics_offset_ms: 0,
            translucent: true,
        }
    }
}

impl Settings {
    /// Corrige valores fuera de rango leídos de disco.
    pub fn sanitize(&mut self) {
        if !self.volume.is_finite() {
            self.volume = 1.0;
        }
        self.volume = self.volume.clamp(0.0, 1.0);
        self.window_width = self.window_width.clamp(900, 7680);
        self.window_height = self.window_height.clamp(600, 4320);
        self.rotation_secs = self.rotation_secs.min(120);
        self.lyrics_offset_ms = self.lyrics_offset_ms.clamp(-60_000, 60_000);
        if self
            .queue_index
            .is_some_and(|index| index >= self.queue_paths.len())
        {
            self.queue_index = None;
        }
        self.library_folders.sort();
        self.library_folders.dedup();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_are_valid() {
        let s = Settings::default();
        assert_eq!(s.volume, 1.0);
        assert!(!s.shuffle);
        assert_eq!(s.repeat, RepeatMode::Off);
        assert_eq!(s.window_width, 1100);
    }

    #[test]
    fn translucent_defaults_on_and_roundtrips() {
        let missing: Settings = serde_json::from_str("{}").unwrap();
        assert!(missing.translucent);
        let off = Settings {
            translucent: false,
            ..Settings::default()
        };
        let back: Settings = serde_json::from_str(&serde_json::to_string(&off).unwrap()).unwrap();
        assert!(!back.translucent);
    }

    #[test]
    fn json_roundtrip() {
        let s = Settings {
            volume: 0.42,
            repeat: RepeatMode::All,
            theme: ThemeMode::Dark,
            library_folders: vec![PathBuf::from("/música"), PathBuf::from("/otra")],
            ..Settings::default()
        };

        let json = serde_json::to_string(&s).unwrap();
        let back: Settings = serde_json::from_str(&json).unwrap();
        assert_eq!(s, back);
    }

    #[test]
    fn unknown_fields_and_partial_json_use_defaults() {
        let s: Settings = serde_json::from_str(r#"{"volume": 0.3, "futuro": true}"#).unwrap();
        assert_eq!(s.volume, 0.3);
        assert_eq!(s.window_width, 1100);
    }

    #[test]
    fn sanitize_clamps_and_dedups() {
        let mut s = Settings {
            volume: 12.0,
            window_width: 10,
            window_height: 99_999,
            library_folders: vec![
                PathBuf::from("/b"),
                PathBuf::from("/a"),
                PathBuf::from("/a"),
            ],
            ..Settings::default()
        };
        s.sanitize();
        assert_eq!(s.volume, 1.0);
        assert_eq!(s.window_width, 900);
        assert_eq!(s.window_height, 4320);
        assert_eq!(s.library_folders.len(), 2);
        assert_eq!(s.library_folders[0], PathBuf::from("/a"));
    }
}
