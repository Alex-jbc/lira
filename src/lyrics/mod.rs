//! Letras: parser LRC, proveedores (local, LRCLIB) y caché.

pub mod lrc;
pub mod lrclib;
pub mod store;

pub use lrc::{LyricLine, Lyrics};
pub use store::{LoadedLyrics, LyricsSource, load};
