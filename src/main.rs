#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

use lira::app::application;

/// Solo el paquete redistribuible tiene bin/lira.exe y lib/gstreamer-1.0.
/// En desarrollo se usa el entorno de MSYS2.
#[cfg(windows)]
fn configure_bundle() {
    let Ok(exe) = std::env::current_exe() else {
        return;
    };
    let Some(root) = exe.parent().and_then(std::path::Path::parent) else {
        return;
    };
    let plugins = root.join("lib/gstreamer-1.0");
    if !plugins.is_dir() {
        return;
    }
    // SAFETY: antes de inicializar GTK, GStreamer o cualquier hilo.
    unsafe {
        std::env::set_var("GST_PLUGIN_SYSTEM_PATH_1_0", plugins);
        // Los complementos del paquete se registran en el propio proceso.
        std::env::set_var("GST_REGISTRY_FORK", "no");
        if std::env::var_os("SSL_CERT_FILE").is_none() {
            std::env::set_var("SSL_CERT_FILE", root.join("etc/ssl/cert.pem"));
        }
    }
}

fn main() -> glib::ExitCode {
    #[cfg(windows)]
    configure_bundle();

    // GTK elige el renderizador al inicializarse. En equipos modestos el
    // renderizador GL añade decenas de MB; Cairo mantiene el consumo dentro del
    // objetivo y basta para una interfaz estática. Se puede forzar otro con
    // `GSK_RENDERER=gl` o `GSK_RENDERER=vulkan`.
    if std::env::var_os("GSK_RENDERER").is_none() {
        // SAFETY: se ejecuta antes de crear cualquier hilo de GTK/GStreamer.
        unsafe { std::env::set_var("GSK_RENDERER", "cairo") };
    }
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info")).init();
    application::run()
}
