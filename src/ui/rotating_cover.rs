//! Portada circular que gira en sentido horario.
//!
//! Se dibuja con Cairo para no depender del renderizador GL. El giro continúa
//! aunque la reproducción esté en pausa, y la velocidad se comparte mediante un
//! `Cell` que la ventana actualiza desde el menú de preferencias.

use std::cell::{Cell, RefCell};
use std::f64::consts::TAU;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use gtk::prelude::*;

use crate::ui::covers;

pub struct RotatingCover {
    pub root: gtk::Stack,
    area: gtk::DrawingArea,
    placeholder: gtk::Image,
    surface: Rc<RefCell<Option<cairo::ImageSurface>>>,
    angle: Rc<Cell<f64>>,
    current_path: Rc<RefCell<Option<PathBuf>>>,
    size: Cell<i32>,
}

impl RotatingCover {
    /// `size` es el lado del cuadrado, en píxeles lógicos. `period_secs`
    /// contiene los segundos por vuelta; `0` congela la imagen.
    pub fn new(size: i32, period_secs: Rc<Cell<u32>>) -> Self {
        Self::build(size, Some(period_secs))
    }

    /// Una portada fija no necesita despertar el reloj de animación de GTK.
    #[cfg(windows)]
    pub fn fixed(size: i32) -> Self {
        Self::build(size, None)
    }

    fn build(size: i32, period_secs: Option<Rc<Cell<u32>>>) -> Self {
        let root = gtk::Stack::new();
        root.add_css_class("cover");
        root.set_size_request(size, size);
        root.set_halign(gtk::Align::Center);
        root.set_valign(gtk::Align::Center);
        root.set_overflow(gtk::Overflow::Hidden);

        let placeholder = gtk::Image::from_icon_name("audio-x-generic-symbolic");
        placeholder.set_pixel_size((size / 4).clamp(24, 110));
        placeholder.set_halign(gtk::Align::Center);
        placeholder.set_valign(gtk::Align::Center);
        placeholder.add_css_class("dim");

        let area = gtk::DrawingArea::new();
        area.set_size_request(size, size);
        area.set_halign(gtk::Align::Fill);
        area.set_valign(gtk::Align::Fill);

        root.add_named(&placeholder, Some("empty"));
        root.add_named(&area, Some("art"));
        root.set_visible_child_name("empty");

        let surface: Rc<RefCell<Option<cairo::ImageSurface>>> = Rc::new(RefCell::new(None));
        let angle = Rc::new(Cell::new(0.0_f64));
        let current_path = Rc::new(RefCell::new(None::<PathBuf>));

        {
            let surface = surface.clone();
            let angle = angle.clone();
            area.set_draw_func(move |_, cr, width, height| {
                let w = f64::from(width);
                let h = f64::from(height);
                let radius = w.min(h) / 2.0;
                if radius <= 0.0 {
                    return;
                }

                if let Some(image) = surface.borrow().as_ref() {
                    let image_width = f64::from(image.width());
                    let image_height = f64::from(image.height());
                    let _ = cr.save();
                    cr.arc(w / 2.0, h / 2.0, radius, 0.0, TAU);
                    cr.clip();
                    cr.translate(w / 2.0, h / 2.0);
                    cr.rotate(angle.get());
                    let _ = cr.set_source_surface(image, -image_width / 2.0, -image_height / 2.0);
                    let _ = cr.paint();
                    let _ = cr.restore();
                }
            });
        }

        if let Some(period_secs) = period_secs {
            let last_frame_tick = Cell::new(0i64);
            let last_draw_tick = Cell::new(0i64);
            let surface_tick = surface.clone();
            let angle_tick = angle.clone();
            area.add_tick_callback(move |area, clock| {
                let now = clock.frame_time();
                let previous = last_frame_tick.replace(now);
                if previous == 0 {
                    return glib::ControlFlow::Continue;
                }
                // La vista zen y la normal existen a la vez, pero solo una está
                // mapeada. Sin este filtro el giro oculto también consume CPU.
                if !area.is_mapped() {
                    return glib::ControlFlow::Continue;
                }
                let period = period_secs.get();
                // «Sin giro» es también el modo de bajo consumo: no hace falta
                // repintar mientras la imagen no cambie.
                if period == 0 {
                    return glib::ControlFlow::Continue;
                }
                let delta = (now - previous) as f64 / 1_000_000.0;
                if delta > 0.0 && surface_tick.borrow().is_some() {
                    let next = (angle_tick.get() + delta * TAU / f64::from(period)) % TAU;
                    angle_tick.set(next);
                }
                // 20 fps bastan para un giro de 20 s por vuelta y reducen a la
                // mitad el coste de repintado con el renderizador Cairo.
                if now - last_draw_tick.get() >= 50_000 {
                    last_draw_tick.set(now);
                    area.queue_draw();
                }
                glib::ControlFlow::Continue
            });
        }

        Self {
            root,
            area,
            placeholder,
            surface,
            angle,
            current_path,
            size: Cell::new(size),
        }
    }

    /// Cambia el lado de la portada sin recrear la vista (zen compacto frente
    /// a pantalla completa). Vuelve a escalar la carátula actual.
    pub fn set_size(&self, size: i32) {
        if self.size.get() == size {
            return;
        }
        self.size.set(size);
        self.root.set_size_request(size, size);
        self.area.set_size_request(size, size);
        self.placeholder.set_pixel_size((size / 4).clamp(24, 110));
        let path = self.current_path.borrow().clone();
        if let Some(path) = path {
            match covers::square_surface(&path, size) {
                Some(image) => {
                    *self.surface.borrow_mut() = Some(image);
                    self.area.queue_draw();
                }
                None => {
                    *self.surface.borrow_mut() = None;
                    self.root.set_visible_child_name("empty");
                }
            }
        }
    }

    /// Cambia la carátula. Si la ruta no se puede leer, muestra el icono.
    pub fn set_cover(&self, path: Option<&Path>) {
        if self.current_path.borrow().as_deref() == path {
            return;
        }
        *self.current_path.borrow_mut() = path.map(Path::to_path_buf);
        self.angle.set(0.0);

        let image = path.and_then(|path| covers::square_surface(path, self.size.get()));
        match image {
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
