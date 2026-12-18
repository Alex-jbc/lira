//! Modo widget: ventana pequeña, sin decoración, con los controles esenciales.
//!
//! Se abre como ventana independiente y ocupa el lugar de la ventana
//! principal, igual que la notificación de reproducción del escritorio:
//! portada circular, progreso y transporte. La ventana se arrastra desde
//! cualquier zona libre mediante `WindowHandle`.

use std::cell::Cell;
use std::rc::Rc;

use gtk::prelude::*;

use crate::app::state::PlayerModel;
use crate::audio::AudioEngine;
use crate::ui::player_bar::volume_icon;
use crate::ui::rotating_cover::RotatingCover;

/// Tamaño de la ventana. La tarjeta visible es un poco menor por el margen
/// que deja sitio a la sombra.
pub const WIDGET_WIDTH: i32 = 400;
pub const WIDGET_HEIGHT: i32 = 112;
const WIDGET_COVER: i32 = 64;

pub struct WidgetView {
    pub window: gtk::Window,
    card: gtk::Box,
}

impl WidgetView {
    pub fn new<A: IsA<gtk::Application>>(
        app: &A,
        model: &PlayerModel,
        engine: &AudioEngine,
        #[cfg(not(windows))] rotation_secs: Rc<Cell<u32>>,
        on_exit: Rc<dyn Fn()>,
        translucent: bool,
    ) -> Self {
        let window = gtk::Window::builder()
            .application(app)
            .title("Lira")
            .decorated(false)
            .resizable(false)
            .default_width(WIDGET_WIDTH)
            .default_height(WIDGET_HEIGHT)
            .build();
        window.set_size_request(WIDGET_WIDTH, WIDGET_HEIGHT);
        window.add_css_class("widget-window");

        #[cfg(windows)]
        {
            let active = engine.clone();
            window.connect_map(move |window| {
                super::windows::pin_widget(window);
                active.set_widget_mode(true);
            });
            let inactive = engine.clone();
            window.connect_unmap(move |_| inactive.set_widget_mode(false));
        }

        let card = gtk::Box::new(gtk::Orientation::Horizontal, 12);
        card.add_css_class("widget-card");
        card.set_margin_top(6);
        card.set_margin_bottom(6);
        card.set_margin_start(6);
        card.set_margin_end(6);

        #[cfg(windows)]
        let cover = Rc::new(RotatingCover::fixed(WIDGET_COVER));
        #[cfg(not(windows))]
        let cover = Rc::new(RotatingCover::new(WIDGET_COVER, rotation_secs));
        cover.root.add_css_class("widget-cover");
        cover.root.set_valign(gtk::Align::Center);
        card.append(&cover.root);

        // -- Columna derecha: título, artista, progreso y controles ----------
        let column = gtk::Box::new(gtk::Orientation::Vertical, 1);
        column.set_hexpand(true);
        column.set_valign(gtk::Align::Center);

        let title = gtk::Label::new(Some("Sin reproducción"));
        title.set_xalign(0.0);
        title.set_ellipsize(gtk::pango::EllipsizeMode::End);
        title.set_max_width_chars(30);
        title.add_css_class("widget-title");

        let artist = gtk::Label::new(Some(""));
        artist.set_xalign(0.0);
        artist.set_ellipsize(gtk::pango::EllipsizeMode::End);
        artist.set_max_width_chars(32);
        artist.add_css_class("widget-artist");
        artist.add_css_class("dim");

        let seek = gtk::Scale::with_range(gtk::Orientation::Horizontal, 0.0, 1.0, 0.005);
        seek.add_css_class("seek");
        seek.set_draw_value(false);
        seek.set_hexpand(true);
        seek.set_margin_top(2);
        seek.set_valign(gtk::Align::Center);
        seek.set_tooltip_text(Some("Posición de reproducción"));
        // La ventana pequeña se maneja con el ratón; el foco se queda en los
        // botones para no mostrar el tirador de la barra al abrirla.
        seek.set_focusable(false);

        // -- Controles ------------------------------------------------------
        let controls = gtk::Box::new(gtk::Orientation::Horizontal, 4);
        controls.set_margin_top(2);

        let previous = gtk::Button::from_icon_name("media-skip-backward-symbolic");
        previous.add_css_class("flat");
        previous.add_css_class("widget-control");
        previous.set_tooltip_text(Some("Anterior"));

        let play = gtk::Button::from_icon_name("media-playback-start-symbolic");
        play.add_css_class("widget-play");
        play.set_tooltip_text(Some("Reproducir o pausar"));

        let next = gtk::Button::from_icon_name("media-skip-forward-symbolic");
        next.add_css_class("flat");
        next.add_css_class("widget-control");
        next.set_tooltip_text(Some("Siguiente"));

        let volume_button = gtk::MenuButton::builder()
            .icon_name("audio-volume-high-symbolic")
            .tooltip_text("Volumen")
            .build();
        volume_button.add_css_class("flat");
        volume_button.add_css_class("widget-control");

        let volume_scale = gtk::Scale::with_range(gtk::Orientation::Horizontal, 0.0, 1.0, 0.01);
        volume_scale.set_draw_value(false);
        volume_scale.set_size_request(150, -1);

        let mute = gtk::Button::with_label("Silenciar");
        mute.add_css_class("flat");
        mute.set_halign(gtk::Align::Start);

        let volume_box = gtk::Box::new(gtk::Orientation::Vertical, 8);
        volume_box.set_margin_top(10);
        volume_box.set_margin_bottom(10);
        volume_box.set_margin_start(10);
        volume_box.set_margin_end(10);
        volume_box.append(&volume_scale);
        volume_box.append(&mute);

        let popover = gtk::Popover::new();
        popover.set_child(Some(&volume_box));
        volume_button.set_popover(Some(&popover));

        // La salida vive en la esquina superior derecha, junto al título, para
        // que la fila de controles pueda quedar centrada.
        let exit = gtk::Button::from_icon_name("view-restore-symbolic");
        exit.add_css_class("flat");
        exit.add_css_class("widget-exit");
        exit.set_valign(gtk::Align::Start);
        exit.set_tooltip_text(Some("Volver a la ventana principal (Esc)"));

        let info = gtk::Box::new(gtk::Orientation::Vertical, 1);
        info.set_hexpand(true);
        info.set_valign(gtk::Align::Center);
        info.append(&title);
        info.append(&artist);

        let header = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        header.append(&info);
        header.append(&exit);

        controls.set_halign(gtk::Align::Center);
        controls.append(&previous);
        controls.append(&play);
        controls.append(&next);
        controls.append(&volume_button);

        column.append(&header);
        column.append(&seek);
        column.append(&controls);
        card.append(&column);

        let handle = gtk::WindowHandle::new();
        handle.set_child(Some(&card));
        window.set_child(Some(&handle));

        // -- Acciones ------------------------------------------------------
        let engine_previous = engine.clone();
        previous.connect_clicked(move |_| engine_previous.previous());

        let engine_next = engine.clone();
        next.connect_clicked(move |_| engine_next.next());

        let engine_play = engine.clone();
        let model_play = model.clone();
        play.connect_clicked(move |_| {
            if model_play.current_track().is_some() {
                engine_play.toggle();
            }
        });

        let exit_cb = on_exit.clone();
        exit.connect_clicked(move |_| exit_cb());

        let keys = gtk::EventControllerKey::new();
        let exit_key = on_exit.clone();
        keys.connect_key_pressed(move |_, key, _, _| {
            if key == gdk::Key::Escape {
                exit_key();
                return glib::Propagation::Stop;
            }
            glib::Propagation::Proceed
        });
        window.add_controller(keys);

        // Cerrar con el gestor de ventanas (Alt+F4) vuelve a la ventana normal.
        let exit_close = on_exit.clone();
        window.connect_close_request(move |_| {
            exit_close();
            glib::Propagation::Stop
        });

        // -- Sincronización -------------------------------------------------
        let initial = model.snapshot();
        seek.set_value(initial.progress());
        volume_scale.set_value(initial.volume);
        volume_button.set_icon_name(volume_icon(initial.volume, initial.muted));
        if let Some(track) = initial.current() {
            title.set_text(&track.title);
            artist.set_text(&track.subtitle());
            cover.set_cover(track.cover_path.as_deref());
        }
        if initial.playing {
            play.set_icon_name("media-playback-pause-symbolic");
        }

        let title_model = title.clone();
        let artist_model = artist.clone();
        let play_model = play.clone();
        let cover_model = cover.clone();
        let volume_button_model = volume_button.clone();
        let volume_scale_model = volume_scale.clone();
        let mute_model = mute.clone();
        let guard_volume = Rc::new(Cell::new(false));
        let guard_volume_model = guard_volume.clone();

        model.subscribe(move |data| {
            play_model.set_icon_name(if data.playing {
                "media-playback-pause-symbolic"
            } else {
                "media-playback-start-symbolic"
            });
            play_model.set_tooltip_text(Some(if data.playing { "Pausar" } else { "Reproducir" }));

            match data.current() {
                Some(track) => {
                    title_model.set_text(&track.title);
                    artist_model.set_text(&track.subtitle());
                    cover_model.set_cover(track.cover_path.as_deref());
                }
                None => {
                    title_model.set_text("Sin reproducción");
                    artist_model.set_text("");
                    cover_model.set_cover(None);
                }
            }

            volume_button_model.set_icon_name(volume_icon(data.volume, data.muted));
            mute_model.set_label(if data.muted {
                "Activar sonido"
            } else {
                "Silenciar"
            });
            if (volume_scale_model.value() - data.volume).abs() > 0.001 {
                guard_volume_model.set(true);
                volume_scale_model.set_value(data.volume);
                guard_volume_model.set(false);
            }
        });

        let seek_model = seek.clone();
        let guard_seek = Rc::new(Cell::new(false));
        let guard_seek_model = guard_seek.clone();
        model.subscribe_position(move |position, duration| {
            guard_seek_model.set(true);
            let fraction = match duration {
                Some(total) if total > 0.0 => (position / total).clamp(0.0, 1.0),
                _ => 0.0,
            };
            seek_model.set_value(fraction);
            guard_seek_model.set(false);
        });

        let engine_seek = engine.clone();
        let guard_seek_value = guard_seek.clone();
        seek.connect_change_value(move |_, _, value| {
            if !guard_seek_value.get() {
                engine_seek.seek_fraction(value);
            }
            glib::Propagation::Proceed
        });

        let engine_volume = engine.clone();
        let guard_volume_value = guard_volume.clone();
        volume_scale.connect_value_changed(move |scale| {
            if !guard_volume_value.get() {
                engine_volume.set_volume(scale.value());
            }
        });

        let engine_mute = engine.clone();
        mute.connect_clicked(move |_| engine_mute.toggle_mute());

        let view = Self { window, card };
        view.set_translucent(translucent);
        view
    }

    /// Alterna el fondo translúcido de la tarjeta sin recrear la ventana.
    pub fn set_translucent(&self, enabled: bool) {
        if enabled {
            self.card.add_css_class("translucent");
            self.card.remove_css_class("solid");
        } else {
            self.card.add_css_class("solid");
            self.card.remove_css_class("translucent");
        }
    }
}
