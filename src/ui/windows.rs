//! Integración nativa del widget con el orden de ventanas de Windows.

use std::ffi::c_void;

use gtk::prelude::*;

type Hwnd = *mut c_void;

#[link(name = "gtk-4")]
unsafe extern "C" {
    fn gdk_win32_surface_get_handle(surface: *mut gdk::ffi::GdkSurface) -> Hwnd;
}

#[link(name = "user32")]
unsafe extern "system" {
    fn SetWindowPos(hwnd: Hwnd, after: Hwnd, x: i32, y: i32, cx: i32, cy: i32, flags: u32) -> i32;
}

/// Se aplica una vez al mostrar la ventana. Windows conserva el orden sin
/// temporizadores, sondeos de foco ni activaciones periódicas.
pub fn pin_widget(window: &gtk::Window) {
    const HWND_TOPMOST: Hwnd = -1isize as Hwnd;
    const SWP_NOSIZE: u32 = 0x0001;
    const SWP_NOMOVE: u32 = 0x0002;
    const SWP_NOACTIVATE: u32 = 0x0010;

    let Some(surface) = window.surface() else {
        return;
    };
    // SAFETY: la señal map se ejecuta en el hilo de GTK. La referencia
    // a la superficie Win32 sigue viva mientras se usa su HWND prestado.
    let hwnd = unsafe { gdk_win32_surface_get_handle(surface.as_ptr()) };
    if hwnd.is_null() {
        log::warn!("No se obtuvo la ventana nativa del widget");
        return;
    }
    let flags = SWP_NOSIZE | SWP_NOMOVE | SWP_NOACTIVATE;
    // SAFETY: HWND válido de esta ventana y constante de orden de Win32.
    if unsafe { SetWindowPos(hwnd, HWND_TOPMOST, 0, 0, 0, 0, flags) } == 0 {
        log::warn!(
            "No se pudo fijar el widget: {}",
            std::io::Error::last_os_error()
        );
    }
}
