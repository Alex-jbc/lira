//! Motor de reproducción basado en GStreamer.

pub mod engine;

pub use engine::AudioEngine;

use thiserror::Error;

#[derive(Debug, Error)]
pub enum AudioError {
    #[error("GStreamer no está disponible: {0}")]
    Init(String),

    #[error("Falta el elemento «playbin3» de GStreamer")]
    MissingPlaybin,

    #[error("No se pudo reproducir «{path}»: {reason}")]
    Playback { path: String, reason: String },
}

/// Traduce un error de GStreamer a un mensaje accionable en español.
pub fn describe_error(err: &glib::Error, debug: Option<&str>) -> String {
    let missing_plugin = matches!(
        err.kind::<gst::CoreError>(),
        Some(gst::CoreError::MissingPlugin)
    ) || matches!(
        err.kind::<gst::StreamError>(),
        Some(gst::StreamError::CodecNotFound)
    );
    if missing_plugin {
        #[cfg(windows)]
        return "Falta un complemento de GStreamer para este formato.\n\
                Extrae el paquete completo de Lira. Si compilas con MSYS2 UCRT64, \
                instala gst-plugins-good y gst-plugins-bad."
            .to_string();
        #[cfg(not(windows))]
        return "Falta un complemento de GStreamer para este formato.\n\
                Fedora: sudo dnf install gstreamer1-plugins-good gstreamer1-plugins-bad-free gstreamer1-plugin-libav\n\
                Flatpak: instala la extensión org.freedesktop.Platform.ffmpeg-full"
            .to_string();
    }
    if let Some(kind) = err.kind::<gst::ResourceError>() {
        return match kind {
            gst::ResourceError::NotFound => {
                "El archivo ya no existe o la ruta no es accesible.".to_string()
            }
            gst::ResourceError::OpenRead => "No hay permisos para leer el archivo.".to_string(),
            gst::ResourceError::NotAuthorized => {
                "El sistema no autoriza el acceso a este archivo.".to_string()
            }
            gst::ResourceError::Failed => {
                format!("El archivo no se pudo decodificar. {}", debug.unwrap_or(""))
            }
            other => format!("Error de reproducción ({other:?})."),
        };
    }
    if let Some(kind) = err.kind::<gst::StreamError>() {
        return match kind {
            gst::StreamError::Decode => {
                "El audio no se pudo decodificar; puede faltar un códec.".to_string()
            }
            gst::StreamError::Demux => {
                "El contenedor no se pudo interpretar o no contiene audio compatible.".to_string()
            }
            gst::StreamError::Failed => {
                "El archivo está dañado o no contiene audio válido.".to_string()
            }
            other => format!("Error en el flujo de audio ({other:?})."),
        };
    }
    err.message().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn local_audio_uri_roundtrips_special_characters() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("Canción #1 (100%).wav");
        let uri = glib::filename_to_uri(&file, None).unwrap();
        assert!(uri.starts_with("file:///"));
        assert!(uri.contains("%23") && uri.contains("%25"));
        assert_eq!(glib::filename_from_uri(&uri).unwrap().0, file);
    }

    #[test]
    fn missing_plugin_mentions_packages() {
        let err = glib::Error::new(gst::CoreError::MissingPlugin, "no decoder");
        let msg = describe_error(&err, None);
        #[cfg(windows)]
        assert!(msg.contains("gst-plugins-bad") && !msg.contains("Fedora"));
        #[cfg(not(windows))]
        assert!(msg.contains("gstreamer1-plugin-libav") && msg.contains("ffmpeg-full"));
    }

    #[test]
    fn not_found_is_explained() {
        let err = glib::Error::new(gst::ResourceError::NotFound, "gone");
        assert!(describe_error(&err, None).contains("no existe"));
    }
}
