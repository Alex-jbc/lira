//! Miniatura cuadrada de carátula con icono de reserva centrado.
//!
//! Se dibuja con Cairo a partir de un `Pixbuf` ya escalado. Evita `GtkPicture`
//! y el cargador Glycin para que las miniatura de la cola no sumen decenas de
//! MB al proceso.

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use cairo::ImageSurface;
use gtk::prelude::*;

use crate::ui::covers;

pub struct CoverCell {
    pub root: gtk::Stack,
    area: gtk::DrawingArea,
    surface: Rc<RefCell<Option<ImageSurface>>>,
    path: RefCell<Option<PathBuf>>,
    size: i32,
}

impl CoverCell {
    pub fn new(size: i32) -> Self {
        let root = gtk::Stack::new();
        root.add_css_class("cover-cell");
        root.set_size_request(size, size);
        root.set_halign(gtk::Align::Center);
        root.set_valign(gtk::Align::Center);
        root.set_overflow(gtk::Overflow::Hidden);

        let icon = gtk::Image::from_icon_name("audio-x-generic-symbolic");
        icon.set_pixel_size((size / 2).clamp(14, 24));
        icon.set_halign(gtk::Align::Center);
        icon.set_valign(gtk::Align::Center);
        icon.add_css_class("dim");

        let area = gtk::DrawingArea::new();
        area.set_size_request(size, size);
        area.set_halign(gtk::Align::Fill);
        area.set_valign(gtk::Align::Fill);

        root.add_named(&icon, Some("empty"));
        root.add_named(&area, Some("art"));
        root.set_visible_child_name("empty");

        let surface: Rc<RefCell<Option<ImageSurface>>> = Rc::new(RefCell::new(None));
        {
            let surface = surface.clone();
            area.set_draw_func(move |_, cr, _, _| {
                let image_ref = surface.borrow();
                let Some(image) = image_ref.as_ref() else {
                    return;
                };
                let _ = cr.set_source_surface(image, 0.0, 0.0);
                let _ = cr.paint();
            });
        }

        Self {
            root,
            area,
            surface,
            path: RefCell::new(None),
            size,
        }
    }

    pub fn set_cover(&self, path: Option<&Path>) {
        if self.path.borrow().as_deref() == path {
            return;
        }
        *self.path.borrow_mut() = path.map(Path::to_path_buf);
        match path.and_then(|path| covers::square_surface(path, self.size)) {
            Some(image) => {
                *self.surface.borrow_mut() = Some(image);
                self.root.set_visible_child_name("art");
                self.area.queue_draw();
            }
            None => {
                *self.surface.borrow_mut() = None;
                self.root.set_visible_child_name("empty");
            }
        }
    }
}
