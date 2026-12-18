//! Carga de carátulas para la interfaz.
//!
//! Las imágenes de álbum no siempre son cuadradas; para la portada circular y
//! la miniatura se recorta el centro y se escala a un cuadrado, de modo que el
//! widget no cambie de tamaño según la relación de aspecto original.
//!
//! Se usa el decodificador `image` y se entrega una superficie Cairo. Así el
//! proceso no carga Glycin ni conserva el mapa completo de una carátula grande
//! solo para pintarla a 40×40.

use std::cell::RefCell;
use std::path::{Path, PathBuf};

use image::{RgbaImage, imageops::FilterType};

/// Lado máximo que se conserva en la caché de miniaturas.
const MASTER_SIZE: i32 = 384;
/// Carátulas distintas que se conservan a la vez (la cola visible y la actual).
const CACHE_LIMIT: usize = 4;

thread_local! {
    static CACHE: RefCell<Vec<(PathBuf, RgbaImage)>> = const { RefCell::new(Vec::new()) };
}

/// Devuelve una imagen cuadrada de `size`×`size` recortando el centro.
pub fn square_image(path: &Path, size: i32) -> Option<RgbaImage> {
    if size <= 0 {
        return None;
    }
    let master = if size <= MASTER_SIZE {
        cached_master(path)?
    } else {
        load_square(path, size)?
    };
    if master.width() == u32::try_from(size).ok()? && master.height() == u32::try_from(size).ok()? {
        return Some(master);
    }
    Some(image::imageops::resize(
        &master,
        u32::try_from(size).ok()?,
        u32::try_from(size).ok()?,
        FilterType::Triangle,
    ))
}

/// Convierte una carátula cuadrada en una superficie Cairo RGB lista para
/// pintar. La caché guarda la imagen decodificada, no una superficie por widget.
pub fn square_surface(path: &Path, size: i32) -> Option<cairo::ImageSurface> {
    let image = square_image(path, size)?;
    rgba_to_surface(&image)
}

fn cached_master(path: &Path) -> Option<RgbaImage> {
    if let Some(found) = CACHE.with(|cache| {
        cache
            .borrow()
            .iter()
            .find(|(cached, _)| cached == path)
            .map(|(_, image)| image.clone())
    }) {
        return Some(found);
    }

    let image = load_square(path, MASTER_SIZE)?;
    CACHE.with(|cache| {
        let mut cache = cache.borrow_mut();
        cache.retain(|(cached, _)| cached != path);
        cache.insert(0, (path.to_path_buf(), image.clone()));
        cache.truncate(CACHE_LIMIT);
    });
    Some(image)
}

/// Carga, recorta el centro y escala una carátula al cuadrado pedido.
///
/// El formato se adivina por el contenido, no por la extensión: las carátulas
/// extraídas de una etiqueta se guardan con la extensión que declara su MIME y,
/// si venía vacío, con un nombre neutro. Sin esto, una carátula válida podía
/// quedarse sin mostrar simplemente por no llamarse `.png` o `.jpg`.
fn load_square(path: &Path, size: i32) -> Option<RgbaImage> {
    let source = image::ImageReader::open(path)
        .ok()?
        .with_guessed_format()
        .ok()?
        .decode()
        .ok()?
        .to_rgba8();
    let (width, height) = source.dimensions();
    let side = width.min(height);
    if side == 0 {
        return None;
    }
    let x = (width - side) / 2;
    let y = (height - side) / 2;
    let cropped = image::imageops::crop_imm(&source, x, y, side, side).to_image();
    let target = u32::try_from(size).ok()?;
    if side == target {
        Some(cropped)
    } else {
        Some(image::imageops::resize(
            &cropped,
            target,
            target,
            FilterType::Triangle,
        ))
    }
}

/// Copia la imagen a una superficie Cairo.
///
/// Cairo guarda `ARgb32` como un entero nativo `0xAARRGGBB`: en máquinas
/// little-endian los bytes son `B, G, R, A` y el alfa debe estar
/// premultiplicado. Escribir tres bytes por píxel (como se hacía antes)
/// desalineaba las filas y entremezclaba los canales, así que la portada se
/// veía como un amasijo gris. Aquí se respeta el *stride* real de la
/// superficie y se escriben los cuatro bytes de cada píxel.
fn rgba_to_surface(image: &RgbaImage) -> Option<cairo::ImageSurface> {
    let width = i32::try_from(image.width()).ok()?;
    let height = i32::try_from(image.height()).ok()?;
    let mut surface = cairo::ImageSurface::create(cairo::Format::ARgb32, width, height).ok()?;
    let stride = usize::try_from(surface.stride()).ok()?;
    let row_len = usize::try_from(width).ok()?.checked_mul(4)?;
    {
        let mut data = surface.data().ok()?;
        for (y, row) in image.rows().enumerate() {
            let start = y.checked_mul(stride)?;
            let end = start.checked_add(row_len)?;
            let target = data.get_mut(start..end)?;
            let (target, _) = target.as_chunks_mut::<4>();
            for (pixel, out) in row.zip(target) {
                let [red, green, blue, alpha] = pixel.0;
                let alpha32 = u32::from(alpha);
                // Alfa premultiplicado, redondeado hacia abajo como Cairo.
                let premultiply = |channel: u8| {
                    u8::try_from(u32::from(channel) * alpha32 / 255).unwrap_or(channel)
                };
                let (red, green, blue) = (premultiply(red), premultiply(green), premultiply(blue));
                #[cfg(target_endian = "little")]
                {
                    out[0] = blue;
                    out[1] = green;
                    out[2] = red;
                    out[3] = alpha;
                }
                #[cfg(target_endian = "big")]
                {
                    out[0] = alpha;
                    out[1] = red;
                    out[2] = green;
                    out[3] = blue;
                }
            }
        }
    }
    surface.mark_dirty();
    Some(surface)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Regresión del fallo que pintaba las carátulas grises: los bytes deben
    /// escribirse de cuatro en cuatro y en el orden que Cairo espera.
    #[test]
    fn surface_keeps_cover_colors() {
        let image = RgbaImage::from_pixel(4, 2, image::Rgba([0x33, 0x66, 0xcc, 0xff]));
        let surface = rgba_to_surface(&image).unwrap();
        assert_eq!((surface.width(), surface.height()), (4, 2));

        // Se pinta en otra superficie y se lee el píxel resultante: así se
        // comprueba lo que Cairo interpreta, no solo el orden de los bytes.
        let mut target = cairo::ImageSurface::create(cairo::Format::ARgb32, 4, 2).unwrap();
        {
            let context = cairo::Context::new(&target).unwrap();
            context.set_source_surface(&surface, 0.0, 0.0).unwrap();
            context.paint().unwrap();
        }
        target.flush();
        let data = target.data().unwrap();
        // ARgb32 se guarda como 0xAARRGGBB; en little-endian: B, G, R, A.
        assert_eq!(&data[0..4], &[0xcc, 0x66, 0x33, 0xff]);
        assert_eq!(&data[4..8], &[0xcc, 0x66, 0x33, 0xff]);
        assert_eq!(&data[8..12], &[0xcc, 0x66, 0x33, 0xff]);
    }

    #[test]
    fn transparent_pixels_keep_premultiplied_alpha() {
        let image = RgbaImage::from_pixel(1, 1, image::Rgba([0xff, 0x40, 0x00, 0x00]));
        let mut surface = rgba_to_surface(&image).unwrap();
        let data = surface.data().unwrap();
        assert_eq!(&data[0..4], &[0, 0, 0, 0]);
    }

    #[test]
    fn square_image_crops_center_and_scales() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("cover.png");
        let mut wide = image::RgbaImage::from_pixel(40, 20, image::Rgba([0, 0, 0, 0xff]));
        // Franja verde solo en el centro; al recortar debe sobrevivir.
        for x in 15..25 {
            for y in 0..20 {
                wide.put_pixel(x, y, image::Rgba([0, 0xff, 0, 0xff]));
            }
        }
        wide.save(&path).unwrap();

        let square = square_image(&path, 20).unwrap();
        assert_eq!((square.width(), square.height()), (20, 20));
        let center = square.get_pixel(10, 10).0;
        assert!(center[1] > 200, "el recorte debe conservar el centro");
    }
}
