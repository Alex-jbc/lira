//! Lira: reproductor de música minimalista para Linux y Windows.
//!
//! La lógica de negocio vive en módulos independientes de GTK para poder
//! probarse sin interfaz gráfica (`audio` es la única excepción, porque
//! envuelve GStreamer).

pub mod app;
pub mod audio;
pub mod library;
pub mod lyrics;
#[cfg(target_os = "linux")]
pub mod mpris;
pub mod playlist;
pub mod settings;
pub mod ui;
pub mod utils;

/// Identificador de aplicación (también usado por Flatpak y MPRIS).
pub const APP_ID: &str = "io.github.xsouls.Lira";
pub const APP_NAME: &str = "Lira";
pub const APP_VERSION: &str = env!("CARGO_PKG_VERSION");
