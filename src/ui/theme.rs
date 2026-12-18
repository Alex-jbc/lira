use std::cell::RefCell;
use std::path::{Path, PathBuf};

use crate::settings::ThemeMode;
use crate::ui::covers;

const STYLE: &str = include_str!("../../data/style.css");

thread_local! {
    static ACCENT_PROVIDER: RefCell<Option<gtk::CssProvider>> = const { RefCell::new(None) };
    static ACCENT_SIGNATURE: RefCell<Option<(Option<PathBuf>, bool)>> = const { RefCell::new(None) };
}

/// Instala la hoja de estilos propia. Usa los colores con nombre de
/// libadwaita, por lo que respeta tema claro/oscuro automáticamente.
pub fn install_css() {
    let provider = gtk::CssProvider::new();
    provider.load_from_string(STYLE);
    if let Some(display) = gdk::Display::default() {
        gtk::style_context_add_provider_for_display(
            &display,
            &provider,
            gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
        );
    } else {
        log::warn!("no hay display: no se pudo instalar el CSS");
    }
}

pub fn apply_color_scheme(mode: ThemeMode) {
    let manager = adw::StyleManager::default();
    manager.set_color_scheme(match mode {
        ThemeMode::System => adw::ColorScheme::Default,
        ThemeMode::Light => adw::ColorScheme::ForceLight,
        ThemeMode::Dark => adw::ColorScheme::ForceDark,
    });
}

/// Aplica un acento derivado de la portada. La regla usa un proveedor aparte
/// para poder retirarlo al cambiar de pista sin acumular hojas de estilo.
pub fn apply_dynamic_accent(cover_path: Option<&Path>, enabled: bool) {
    let signature = (cover_path.map(Path::to_path_buf), enabled);
    let unchanged = ACCENT_SIGNATURE.with(|last| last.borrow().as_ref() == Some(&signature));
    if unchanged {
        return;
    }
    ACCENT_SIGNATURE.with(|last| *last.borrow_mut() = Some(signature));

    let color = if enabled {
        cover_path.and_then(dominant_color)
    } else {
        None
    };

    let provider = gtk::CssProvider::new();
    let css = match color {
        Some((r, g, b)) => format!(
            "@define-color accent_color #{r:02x}{g:02x}{b:02x};\n\
             .seek highlight {{ background-color: #{r:02x}{g:02x}{b:02x}; }}\n\
             .play-button {{ background-color: #{r:02x}{g:02x}{b:02x}; color: #ffffff; }}\n\
             .panel .lyrics-line.active {{ color: #{r:02x}{g:02x}{b:02x}; }}\n"
        ),
        None => String::new(),
    };
    provider.load_from_string(&css);

    let Some(display) = gdk::Display::default() else {
        return;
    };
    ACCENT_PROVIDER.with(|slot| {
        if let Some(previous) = slot.borrow_mut().take() {
            gtk::style_context_remove_provider_for_display(&display, &previous);
        }
        gtk::style_context_add_provider_for_display(
            &display,
            &provider,
            gtk::STYLE_PROVIDER_PRIORITY_APPLICATION + 1,
        );
        *slot.borrow_mut() = Some(provider.clone());
    });
}

/// Color representativo de la portada: media ponderada por saturación.
fn dominant_color(path: &Path) -> Option<(u8, u8, u8)> {
    let image = covers::square_image(path, 32)?;

    let mut red = 0u64;
    let mut green = 0u64;
    let mut blue = 0u64;
    let mut weight_sum = 0u64;
    for pixel in image.pixels() {
        let [r, g, b, a] = pixel.0;
        if a < 128 {
            continue;
        }
        let (r, g, b) = (u64::from(r), u64::from(g), u64::from(b));
        let max = r.max(g).max(b);
        let min = r.min(g).min(b);
        let saturation = max - min;
        let brightness = (r + g + b) / 3;
        // Ignora casi negros y casi blancos: aportan poco carácter.
        if !(18..=242).contains(&brightness) {
            continue;
        }
        let weight = 1 + saturation * 3;
        red += r * weight;
        green += g * weight;
        blue += b * weight;
        weight_sum += weight;
    }
    if weight_sum == 0 {
        return None;
    }
    let mut color = (
        (red / weight_sum) as u8,
        (green / weight_sum) as u8,
        (blue / weight_sum) as u8,
    );
    // Ajusta el brillo para que el acento sea legible en ambos temas.
    let max = color.0.max(color.1).max(color.2);
    let min = color.0.min(color.1).min(color.2);
    if max < 70 {
        let boost = 70.0 / f32::from(max.max(1));
        color = (
            (f32::from(color.0) * boost).min(255.0) as u8,
            (f32::from(color.1) * boost).min(255.0) as u8,
            (f32::from(color.2) * boost).min(255.0) as u8,
        );
    } else if min > 220 {
        color = (180, 180, 180);
    }
    Some(color)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accent_is_stable_for_solid_image() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("cover.png");
        let image = image::RgbaImage::from_pixel(8, 8, image::Rgba([0x33, 0x66, 0xcc, 0xff]));
        image.save(&path).unwrap();
        let color = dominant_color(&path).unwrap();
        assert_eq!(color, (0x33, 0x66, 0xcc));
    }
}
