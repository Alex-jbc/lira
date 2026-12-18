//! Vista de letras: LRC local, caché y LRCLIB opcional.
//!
//! La carga de red es asíncrona y cada petición lleva un número de generación
//! para no pintar una letra que ya no corresponde a la pista actual.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;

use gtk::prelude::*;

use crate::app::state::PlayerModel;
use crate::library::model::Track;
use crate::lyrics::{LoadedLyrics, Lyrics, load};

/// Dónde se pinta la letra: el panel lateral o la pantalla completa.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum LyricsStyle {
    /// Panel lateral: líneas pequeñas, alineadas a la izquierda.
    Panel,
    /// Pantalla completa: líneas grandes y centradas, con desplazamiento
    /// animado, al estilo de los reproductores de música.
    Zen,
}

pub struct LyricsView {
    pub root: gtk::Box,
    inner: Rc<Inner>,
}

struct Inner {
    content: gtk::Box,
    scroller: gtk::ScrolledWindow,
    title: gtk::Label,
    status: gtk::Label,
    lines: RefCell<Vec<gtk::Label>>,
    synced: RefCell<Option<Lyrics>>,
    active: Cell<Option<usize>>,
    current: RefCell<Option<Track>>,
    generation: Cell<u64>,
    started: Cell<u64>,
    online: Rc<Cell<bool>>,
    offset_ms: i64,
    style: LyricsStyle,
    /// Fuente pendiente (espera al reparto), desplazamiento o transición.
    scroll_anim: Rc<Cell<Option<glib::SourceId>>>,
    /// Fuente de la transición corta del tamaño de la línea activa.
    highlight_anim: Rc<Cell<Option<glib::SourceId>>>,
}

impl LyricsView {
    pub fn new(
        model: &PlayerModel,
        online: Rc<Cell<bool>>,
        offset_ms: i64,
        style: LyricsStyle,
    ) -> Self {
        let zen = style == LyricsStyle::Zen;
        let root = gtk::Box::new(gtk::Orientation::Vertical, if zen { 0 } else { 8 });
        root.set_vexpand(true);
        if zen {
            root.add_css_class("zen-lyrics");
        }

        let title = gtk::Label::new(Some("Letras"));
        title.add_css_class("caption");
        title.add_css_class("dim");
        title.set_halign(gtk::Align::Start);
        title.set_visible(!zen);

        let status = gtk::Label::new(Some("Sin reproducción"));
        status.add_css_class("small");
        status.add_css_class("dim");
        status.set_wrap(true);
        if zen {
            status.add_css_class("zen-lyrics-status");
            status.set_halign(gtk::Align::Center);
            status.set_justify(gtk::Justification::Center);
            status.set_xalign(0.5);
            status.set_margin_top(24);
        } else {
            status.set_halign(gtk::Align::Start);
            status.set_xalign(0.0);
        }

        let content = gtk::Box::new(gtk::Orientation::Vertical, if zen { 10 } else { 7 });
        content.set_margin_top(if zen { 180 } else { 8 });
        content.set_margin_bottom(if zen { 180 } else { 8 });
        content.set_margin_start(if zen { 32 } else { 6 });
        content.set_margin_end(if zen { 32 } else { 6 });
        content.set_valign(gtk::Align::Start);

        let scroller = gtk::ScrolledWindow::new();
        scroller.set_policy(gtk::PolicyType::Never, gtk::PolicyType::Automatic);
        scroller.set_vexpand(true);
        scroller.set_child(Some(&content));
        scroller.add_css_class("lyrics-scroller");

        root.append(&title);
        root.append(&status);
        root.append(&scroller);

        let inner = Rc::new(Inner {
            content,
            scroller,
            title,
            status,
            lines: RefCell::new(Vec::new()),
            synced: RefCell::new(None),
            active: Cell::new(None),
            current: RefCell::new(None),
            generation: Cell::new(0),
            started: Cell::new(0),
            online,
            offset_ms,
            style,
            scroll_anim: Rc::new(Cell::new(None)),
            highlight_anim: Rc::new(Cell::new(None)),
        });

        // Un listener creado después de que una pista ya sonara debe adoptar esa
        // pista: si adopta una, marca el estado pendiente para que la primera vez
        // que la vista se muestre cargue su letra.
        *inner.current.borrow_mut() = model.current_track();
        if model.current_track().is_some() {
            inner.generation.set(1);
        }

        // Deja media pantalla de aire arriba y abajo para poder centrar la
        // primera y la última línea, como en un karaoke.
        if zen {
            let content = inner.content.clone();
            inner
                .scroller
                .connect_notify_local(Some("height"), move |scroller, _| {
                    let pad = (scroller.height() / 2).max(0);
                    content.set_margin_top(pad);
                    content.set_margin_bottom(pad);
                });
        }

        {
            let inner = inner.clone();
            let root = root.clone();
            model.subscribe(move |data| {
                let Some(track) = data.current() else {
                    *inner.current.borrow_mut() = None;
                    inner.generation.set(inner.generation.get() + 1);
                    inner.started.set(0);
                    inner.clear();
                    inner.title.set_text("Letras");
                    inner.report("La letra aparecerá aquí al reproducir una canción.");
                    return;
                };

                if inner
                    .current
                    .borrow()
                    .as_ref()
                    .is_some_and(|current| same_lyrics_source(current, track))
                {
                    return;
                }
                if let Some(previous) = inner.current.borrow().as_ref() {
                    log::debug!(
                        "letras: recargando «{}» de «{}» al actualizar metadatos de «{}» de «{}»",
                        track.title,
                        track.artist,
                        previous.title,
                        previous.artist
                    );
                }
                *inner.current.borrow_mut() = Some(track.clone());
                let generation = inner.generation.get() + 1;
                inner.generation.set(generation);
                inner.started.set(0);
                inner.clear();
                inner.title.set_text(&track.title);

                // Cargar y pintar la letra solo cuando la pestaña está visible
                // evita retener fuentes CJK y líneas que el usuario no ve.
                if root.is_mapped() {
                    schedule_load(&inner, track.clone(), generation);
                } else {
                    inner.report("La letra se cargará al abrir esta pestaña.");
                }
            });
        }

        {
            let inner = inner.clone();
            root.connect_map(move |root| {
                if !root.is_mapped() {
                    return;
                }
                let Some(track) = inner.current.borrow().clone() else {
                    return;
                };
                let generation = inner.generation.get();
                if inner.started.get() != generation {
                    schedule_load(&inner, track, generation);
                }
            });
        }

        {
            let inner = inner.clone();
            model.subscribe_position(move |position, _| {
                inner.update_position(position);
            });
        }

        Self { root, inner }
    }

    /// Expuesto para pruebas y para el hook de depuración de capturas.
    #[allow(dead_code)]
    pub fn line_count(&self) -> usize {
        self.inner.lines.borrow().len()
    }
}

/// Espera brevemente si la cola restaurada aún no tiene metadatos. La
/// biblioteca se carga en otro hilo y, sin esta espera, la primera consulta
/// online salía con el nombre del archivo y el artista vacío.
fn schedule_load(inner: &Rc<Inner>, track: Track, generation: u64) {
    inner.started.set(generation);
    if !track.artist.trim().is_empty() {
        start_load(inner, track, generation);
        return;
    }
    inner.report("Esperando metadatos de la pista…");
    let inner = inner.clone();
    glib::timeout_add_local_once(Duration::from_millis(300), move || {
        if inner.generation.get() != generation {
            return;
        }
        start_load(&inner, track, generation);
    });
}

fn start_load(inner: &Rc<Inner>, track: Track, generation: u64) {
    inner.started.set(generation);
    inner.report("Buscando letra…");
    let inner = inner.clone();
    glib::spawn_future_local(async move {
        let result = load(&track, inner.online.get()).await;
        if inner.generation.get() != generation {
            return;
        }
        match result {
            Ok(Some(loaded)) => inner.show(loaded),
            Ok(None) => {
                inner.report(if inner.online.get() {
                    "Sin letra local ni en LRCLIB. Puedes añadir un archivo .lrc junto al audio."
                } else {
                    "Sin letra local. Activa la búsqueda en línea en el menú para consultar LRCLIB."
                });
            }
            Err(err) => inner.report(&format!("No se pudo cargar la letra: {err}")),
        }
    });
}

impl Inner {
    /// Mensaje informativo; en pantalla completa siempre se muestra.
    fn report(&self, text: &str) {
        self.status.set_text(text);
        if self.style == LyricsStyle::Zen {
            self.status.set_visible(true);
        }
    }

    /// Estado final de una letra ya cargada. En pantalla completa la propia
    /// letra habla por sí sola y el rótulo sobra.
    fn finish(&self, text: &str) {
        self.status.set_text(text);
        if self.style == LyricsStyle::Zen {
            self.status.set_visible(false);
        }
    }

    fn clear(&self) {
        while let Some(child) = self.content.first_child() {
            self.content.remove(&child);
        }
        self.lines.borrow_mut().clear();
        *self.synced.borrow_mut() = None;
        self.active.set(None);
    }

    fn show(&self, loaded: LoadedLyrics) {
        self.finish(&format!("Letra · {}", loaded.source.label()));
        match &loaded.lyrics {
            Lyrics::Synced { lines, .. } => {
                if lines.is_empty() {
                    self.report("La letra no tiene líneas.");
                    return;
                }
                let mut widgets = Vec::with_capacity(lines.len());
                for line in lines {
                    let label = lyric_label(&line.text, self.style);
                    self.content.append(&label);
                    widgets.push(label);
                }
                *self.lines.borrow_mut() = widgets;
                *self.synced.borrow_mut() = Some(loaded.lyrics);
            }
            Lyrics::Plain { lines, .. } => {
                if lines.is_empty() {
                    self.report("La letra no tiene líneas.");
                    return;
                }
                let mut widgets = Vec::with_capacity(lines.len());
                for line in lines {
                    let label = lyric_label(line, self.style);
                    self.content.append(&label);
                    widgets.push(label);
                }
                *self.lines.borrow_mut() = widgets;
                // Sin marcas de tiempo no se inventa una sincronización.
                *self.synced.borrow_mut() = None;
                self.finish("Letra · sin sincronizar");
            }
        }
    }

    fn update_position(&self, position: f64) {
        let Some(lyrics) = self.synced.borrow().clone() else {
            return;
        };
        let position = Duration::from_secs_f64(position.max(0.0));
        let active = lyrics.active_index(position, self.offset_ms);
        if active == self.active.get() {
            return;
        }
        let previous = self.active.get();
        self.active.set(active);

        {
            let lines = self.lines.borrow();
            for (index, label) in lines.iter().enumerate() {
                if Some(index) == active {
                    label.add_css_class("active");
                } else {
                    label.remove_css_class("active");
                }
            }
        }

        // Transición corta del resaltado: la línea que pasa a ser activa crece
        // desde el tamaño de las demás y la que deja de serlo encoge de vuelta.
        if let Some(previous_index) = previous
            && previous_index != active.unwrap_or(usize::MAX)
        {
            let resting_size = if self.style == LyricsStyle::Zen {
                24.0
            } else {
                15.0
            };
            let active_size = if self.style == LyricsStyle::Zen {
                36.0
            } else {
                17.0
            };
            let label = self.lines.borrow()[previous_index].clone();
            label.remove_css_class("active");
            let scale = active_size / resting_size;
            self.set_line_scale(&label, scale);
            self.animate_line_scale(label, scale, 1.0);
        }

        if let Some(index) = active {
            if previous != Some(index) {
                let resting_size = if self.style == LyricsStyle::Zen {
                    24.0
                } else {
                    15.0
                };
                let active_size = if self.style == LyricsStyle::Zen {
                    36.0
                } else {
                    17.0
                };
                let label = self.lines.borrow()[index].clone();
                label.add_css_class("active");
                let scale = resting_size / active_size;
                self.set_line_scale(&label, scale);
                self.animate_line_scale(label, scale, 1.0);
            }
            self.scroll_to_line(index);
        }
    }

    /// Fuente con el factor de escala deseado para una línea (1.0 = tamaño de
    /// reposo).
    fn set_line_scale(&self, label: &gtk::Label, scale: f64) {
        let attrs = gtk::pango::AttrList::new();
        attrs.insert(gtk::pango::AttrFloat::new_scale(scale));
        label.set_attributes(Some(&attrs));
    }

    /// Anima el tamaño de una línea hacia el factor `to` desde `from`, con un
    /// desenlace suave de unos 250 ms.
    fn animate_line_scale(&self, label: gtk::Label, from: f64, to: f64) {
        let anim = self.highlight_anim.clone();
        if let Some(id) = anim.take() {
            id.remove();
        }
        let started = std::time::Instant::now();
        let duration_secs = 0.25;
        let running = anim.clone();
        let id = glib::timeout_add_local(Duration::from_millis(16), move || {
            let t = (started.elapsed().as_secs_f64() / duration_secs).clamp(0.0, 1.0);
            let eased = 1.0 - (1.0 - t).powi(3);
            let scale = from + (to - from) * eased;
            let attrs = gtk::pango::AttrList::new();
            attrs.insert(gtk::pango::AttrFloat::new_scale(scale));
            let label = label.clone();
            label.set_attributes(Some(&attrs));
            if t >= 1.0 {
                running.set(None);
                glib::ControlFlow::Break
            } else {
                glib::ControlFlow::Continue
            }
        });
        anim.set(Some(id));
    }

    /// Lleva la línea activa al centro. En el panel el salto es inmediato; en
    /// pantalla completa se espera al reparto (la línea activa cambia de
    /// tamaño) y se anima el desplazamiento.
    fn scroll_to_line(&self, index: usize) {
        let label = self.lines.borrow().get(index).cloned();
        let Some(label) = label else {
            return;
        };

        if let Some(id) = self.scroll_anim.take() {
            id.remove();
        }

        if self.style != LyricsStyle::Zen {
            self.center_on(&label);
            return;
        }

        let content = self.content.clone();
        let scroller = self.scroller.clone();
        let anim = self.scroll_anim.clone();
        let id = glib::timeout_add_local_once(Duration::from_millis(20), move || {
            // El temporizador ya se consumió: no debe quedar un id rancio que
            // pudiera borrar otra fuente al cancelar la animación.
            anim.set(None);
            let Some(bounds) = label.compute_bounds(&content) else {
                return;
            };
            let adjustment = scroller.vadjustment();
            let target = f64::from(bounds.y()) + f64::from(bounds.height()) / 2.0
                - adjustment.page_size() / 2.0;
            let upper = (adjustment.upper() - adjustment.page_size()).max(adjustment.lower());
            animate_scroll(&anim, &adjustment, target.clamp(adjustment.lower(), upper));
        });
        self.scroll_anim.set(Some(id));
    }

    fn center_on(&self, label: &gtk::Label) {
        let Some(bounds) = label.compute_bounds(&self.content) else {
            return;
        };
        let adjustment = self.scroller.vadjustment();
        let target =
            f64::from(bounds.y()) + f64::from(bounds.height()) / 2.0 - adjustment.page_size() / 2.0;
        let upper = (adjustment.upper() - adjustment.page_size()).max(adjustment.lower());
        adjustment.set_value(target.clamp(adjustment.lower(), upper));
    }
}

/// Desplazamiento suave con desaceleración (unos 320 ms).
fn animate_scroll(
    anim: &Rc<Cell<Option<glib::SourceId>>>,
    adjustment: &gtk::Adjustment,
    target: f64,
) {
    let start = adjustment.value();
    if (target - start).abs() < 1.0 {
        adjustment.set_value(target);
        return;
    }

    let adjustment = adjustment.clone();
    let running = anim.clone();
    let started = std::time::Instant::now();
    let id = glib::timeout_add_local(Duration::from_millis(16), move || {
        let t = (started.elapsed().as_secs_f64() / 0.32).clamp(0.0, 1.0);
        let eased = 1.0 - (1.0 - t).powi(3);
        adjustment.set_value(start + (target - start) * eased);
        if t >= 1.0 {
            running.set(None);
            glib::ControlFlow::Break
        } else {
            glib::ControlFlow::Continue
        }
    });
    anim.set(Some(id));
}

fn lyric_label(text: &str, style: LyricsStyle) -> gtk::Label {
    let label = gtk::Label::new(Some(if text.trim().is_empty() { " " } else { text }));
    label.add_css_class("lyrics-line");
    label.set_wrap(true);
    if style == LyricsStyle::Zen {
        label.set_xalign(0.5);
        label.set_halign(gtk::Align::Center);
        label.set_justify(gtk::Justification::Center);
        label.set_max_width_chars(46);
    } else {
        label.set_xalign(0.0);
        label.set_justify(gtk::Justification::Left);
        label.set_max_width_chars(52);
    }
    label
}

/// La búsqueda de letras depende de estos campos. Si la biblioteca termina de
/// cargar después de la primera consulta, la misma ruta pasa de tener solo el
/// nombre del archivo a tener artista y título reales: hay que recargar.
fn same_lyrics_source(a: &Track, b: &Track) -> bool {
    a.path == b.path
        && a.title == b.title
        && a.artist == b.artist
        && a.album == b.album
        && a.duration.map(|d| d.as_secs()) == b.duration.map(|d| d.as_secs())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn track(title: &str, artist: &str, duration: Option<u64>) -> Track {
        let mut track = Track::from_path(&PathBuf::from("/música/pista.mp3"));
        track.title = title.into();
        track.artist = artist.into();
        track.duration = duration.map(Duration::from_secs);
        track
    }

    #[test]
    fn same_path_with_new_metadata_reloads_lyrics() {
        let bare = track("Pista", "", None);
        let mut enriched = bare.clone();
        enriched.title = "Título real".into();
        enriched.artist = "Artista".into();
        enriched.duration = Some(Duration::from_secs(180));
        assert!(!same_lyrics_source(&bare, &enriched));
        assert!(same_lyrics_source(&enriched, &enriched.clone()));
    }

    #[test]
    fn subsecond_duration_error_does_not_reload() {
        let mut first = track("A", "B", Some(180));
        first.duration = Some(Duration::from_millis(180_400));
        let mut second = first.clone();
        second.duration = Some(Duration::from_millis(180_900));
        assert!(same_lyrics_source(&first, &second));
    }

    #[test]
    fn different_track_path_always_reloads() {
        let first = track("A", "B", None);
        let mut second = first.clone();
        second.path = PathBuf::from("/música/otra.mp3");
        assert!(!same_lyrics_source(&first, &second));
    }
}
