//! Vista zen: portada circular y controles en ventana compacta, o letras a
//! pantalla completa con una barra de reproducción inferior.
//!
//! La ventana decide el tamaño y el modo; esta vista solo cambia de página.

use std::cell::Cell;
use std::rc::Rc;

use gtk::prelude::*;

use crate::app::state::{PlayerData, PlayerModel};
use crate::audio::AudioEngine;
use crate::ui::lyrics_view::{LyricsStyle, LyricsView};
use crate::ui::rotating_cover::RotatingCover;
use crate::utils::time::format_clock;

/// Portada reducida de la barra inferior en pantalla completa.
const BAR_COVER: i32 = 46;

pub struct ZenView {
    pub root: gtk::Box,
    cover: Rc<RotatingCover>,
    stack: gtk::Stack,
    mode_label: gtk::Label,
}

impl ZenView {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        model: &PlayerModel,
        engine: &AudioEngine,
        rotation_secs: Rc<Cell<u32>>,
        on_exit: Rc<dyn Fn()>,
        cover_size: i32,
        lyrics_online: Rc<Cell<bool>>,
        lyrics_offset_ms: i64,
    ) -> Self {
        let root = gtk::Box::new(gtk::Orientation::Vertical, 0);
        root.add_css_class("zen");
        root.set_hexpand(true);
        root.set_vexpand(true);

        let top = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        top.set_margin_top(12);
        top.set_margin_start(16);
        top.set_margin_end(16);

        let mode_label = gtk::Label::new(Some("MODO ZEN"));
        mode_label.add_css_class("caption");
        mode_label.add_css_class("dim");
        mode_label.set_halign(gtk::Align::Start);

        let spacer = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        spacer.set_hexpand(true);

        let exit = gtk::Button::from_icon_name("view-restore-symbolic");
        exit.add_css_class("flat");
        exit.set_tooltip_text(Some("Salir del modo zen (Esc)"));
        let exit_cb = on_exit.clone();
        exit.connect_clicked(move |_| exit_cb());

        top.append(&mode_label);
        top.append(&spacer);
        top.append(&exit);

        let stack = gtk::Stack::new();
        stack.set_transition_type(gtk::StackTransitionType::Crossfade);
        stack.set_transition_duration(180);
        stack.set_vexpand(true);
        stack.set_hhomogeneous(false);
        stack.set_vhomogeneous(false);

        // -- Página compacta: portada, título y transporte -------------------
        let compact = gtk::Box::new(gtk::Orientation::Vertical, 0);
        compact.set_valign(gtk::Align::Center);
        compact.set_halign(gtk::Align::Center);
        compact.set_vexpand(true);
        compact.set_margin_start(24);
        compact.set_margin_end(24);
        compact.set_margin_bottom(24);

        let cover = Rc::new(RotatingCover::new(cover_size, rotation_secs.clone()));
        cover.root.add_css_class("zen-cover");
        cover.root.set_margin_bottom(22);
        compact.append(&cover.root);

        let title = gtk::Label::new(Some("Sin reproducción"));
        title.add_css_class("zen-title");
        title.set_justify(gtk::Justification::Center);
        title.set_wrap(true);
        title.set_max_width_chars(32);
        title.set_ellipsize(gtk::pango::EllipsizeMode::End);

        let artist = gtk::Label::new(Some(""));
        artist.add_css_class("dim");
        artist.set_justify(gtk::Justification::Center);
        artist.set_ellipsize(gtk::pango::EllipsizeMode::End);
        artist.set_max_width_chars(36);
        artist.set_margin_top(4);

        compact.append(&title);
        compact.append(&artist);

        let (controls, play) = transport(engine, model);
        controls.set_margin_top(24);
        compact.append(&controls);

        stack.add_named(&compact, Some("compact"));

        // -- Página de letras: texto grande y barra de reproducción ---------
        let lyrics_page = gtk::Box::new(gtk::Orientation::Vertical, 0);
        let lyrics = LyricsView::new(model, lyrics_online, lyrics_offset_ms, LyricsStyle::Zen);
        lyrics_page.append(&lyrics.root);

        let bar = gtk::CenterBox::new();
        bar.add_css_class("zen-bar");
        bar.set_margin_start(32);
        bar.set_margin_end(32);
        bar.set_margin_top(8);
        bar.set_margin_bottom(4);

        let bar_cover = Rc::new(RotatingCover::new(BAR_COVER, rotation_secs));
        bar_cover.root.add_css_class("zen-cover-small");

        let bar_title = gtk::Label::new(Some("Sin reproducción"));
        bar_title.add_css_class("zen-bar-title");
        bar_title.set_xalign(0.0);
        bar_title.set_ellipsize(gtk::pango::EllipsizeMode::End);
        bar_title.set_max_width_chars(30);

        let bar_artist = gtk::Label::new(Some(""));
        bar_artist.add_css_class("small");
        bar_artist.add_css_class("dim");
        bar_artist.set_xalign(0.0);
        bar_artist.set_ellipsize(gtk::pango::EllipsizeMode::End);
        bar_artist.set_max_width_chars(32);

        let bar_info = gtk::Box::new(gtk::Orientation::Vertical, 1);
        bar_info.set_valign(gtk::Align::Center);
        bar_info.append(&bar_title);
        bar_info.append(&bar_artist);

        let bar_left = gtk::Box::new(gtk::Orientation::Horizontal, 12);
        bar_left.append(&bar_cover.root);
        bar_left.append(&bar_info);

        let (bar_controls, bar_play) = transport(engine, model);
        bar.set_start_widget(Some(&bar_left));
        bar.set_center_widget(Some(&bar_controls));
        lyrics_page.append(&bar);

        let seek_row = gtk::Box::new(gtk::Orientation::Horizontal, 10);
        seek_row.set_margin_start(32);
        seek_row.set_margin_end(32);
        seek_row.set_margin_bottom(14);

        let elapsed = gtk::Label::new(Some("0:00"));
        elapsed.add_css_class("small");
        elapsed.add_css_class("dim");
        elapsed.set_width_chars(5);
        elapsed.set_xalign(1.0);

        let seek = gtk::Scale::with_range(gtk::Orientation::Horizontal, 0.0, 1.0, 0.005);
        seek.add_css_class("seek");
        seek.add_css_class("zen-seek");
        seek.set_draw_value(false);
        seek.set_hexpand(true);
        seek.set_valign(gtk::Align::Center);
        seek.set_focusable(false);
        seek.set_tooltip_text(Some("Posición de reproducción"));

        let total = gtk::Label::new(Some("--:--"));
        total.add_css_class("small");
        total.add_css_class("dim");
        total.set_width_chars(5);
        total.set_xalign(0.0);

        seek_row.append(&elapsed);
        seek_row.append(&seek);
        seek_row.append(&total);
        lyrics_page.append(&seek_row);

        stack.add_named(&lyrics_page, Some("lyrics"));
        stack.set_visible_child_name("compact");

        root.append(&top);
        root.append(&stack);

        // -- Sincronización -------------------------------------------------
        let initial = model.snapshot();
        seek.set_value(initial.progress());
        elapsed.set_text(&initial.elapsed_label());
        total.set_text(&initial.duration_label());

        let title_c = title.clone();
        let artist_c = artist.clone();
        let play_c = play.clone();
        let cover_c = cover.clone();
        let bar_title_c = bar_title.clone();
        let bar_artist_c = bar_artist.clone();
        let bar_play_c = bar_play.clone();
        let bar_cover_c = bar_cover.clone();
        let apply = move |data: &PlayerData| {
            match data.current() {
                Some(track) => {
                    title_c.set_text(&track.title);
                    artist_c.set_text(&track.subtitle());
                    cover_c.set_cover(track.cover_path.as_deref());
                    bar_title_c.set_text(&track.title);
                    bar_artist_c.set_text(&track.subtitle());
                    bar_cover_c.set_cover(track.cover_path.as_deref());
                }
                None => {
                    title_c.set_text("Sin reproducción");
                    artist_c.set_text("");
                    cover_c.set_cover(None);
                    bar_title_c.set_text("Sin reproducción");
                    bar_artist_c.set_text("");
                    bar_cover_c.set_cover(None);
                }
            }
            let icon = if data.playing {
                "media-playback-pause-symbolic"
            } else {
                "media-playback-start-symbolic"
            };
            let tooltip = if data.playing {
                "Pausar (F10)"
            } else {
                "Reproducir (F10)"
            };
            for button in [&play_c, &bar_play_c] {
                button.set_icon_name(icon);
                button.set_tooltip_text(Some(tooltip));
            }
        };

        // La vista puede crearse después de que la pista ya esté sonando; hay
        // que pintar el estado actual antes de esperar la siguiente notificación.
        apply(&model.snapshot());
        model.subscribe(apply);

        let guard = Rc::new(Cell::new(false));
        let guard_c = guard.clone();
        let seek_c = seek.clone();
        let elapsed_c = elapsed.clone();
        let total_c = total.clone();
        model.subscribe_position(move |position, duration| {
            guard_c.set(true);
            let fraction = match duration {
                Some(duration) if duration > 0.0 => (position / duration).clamp(0.0, 1.0),
                _ => 0.0,
            };
            seek_c.set_value(fraction);
            guard_c.set(false);
            elapsed_c.set_text(&format_clock(position));
            total_c.set_text(&duration.map(format_clock).unwrap_or_else(|| "--:--".into()));
        });

        let engine_seek = engine.clone();
        seek.connect_change_value(move |_, _, value| {
            if !guard.get() {
                engine_seek.seek_fraction(value);
            }
            glib::Propagation::Proceed
        });

        Self {
            root,
            cover,
            stack,
            mode_label,
        }
    }

    /// Elige la página: portada en la ventana compacta, letras en pantalla
    /// completa.
    pub fn set_fullscreen(&self, fullscreen: bool) {
        self.stack
            .set_visible_child_name(if fullscreen { "lyrics" } else { "compact" });
        self.mode_label
            .set_text(if fullscreen { "LETRAS" } else { "MODO ZEN" });
    }

    /// Ajusta el marco de la tarjeta según el modo.
    ///
    /// En ventana con transparencia se deja un margen para que se vean la
    /// sombra y las esquinas redondeadas; en pantalla completa la vista ocupa
    /// todo y el fondo es opaco.
    pub fn set_window_frame(&self, windowed: bool, translucent: bool) {
        let margin = if windowed && translucent { 10 } else { 0 };
        self.root.set_margin_top(margin);
        self.root.set_margin_bottom(margin);
        self.root.set_margin_start(margin);
        self.root.set_margin_end(margin);
        if windowed && translucent {
            self.root.add_css_class("translucent-card");
        } else {
            self.root.remove_css_class("translucent-card");
        }
    }

    /// Ajusta la portada al entrar en zen ventana o pantalla completa.
    pub fn set_cover_size(&self, size: i32) {
        self.cover.set_size(size);
    }
}

/// Fila de transporte reutilizada por la portada y la barra de letras.
fn transport(engine: &AudioEngine, model: &PlayerModel) -> (gtk::Box, gtk::Button) {
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 22);
    row.set_halign(gtk::Align::Center);

    let previous = gtk::Button::from_icon_name("media-skip-backward-symbolic");
    previous.add_css_class("flat");
    previous.add_css_class("zen-control");
    previous.set_tooltip_text(Some("Anterior (Ctrl+←)"));

    let play = gtk::Button::from_icon_name("media-playback-start-symbolic");
    play.add_css_class("play-button");
    play.add_css_class("zen-play");
    play.set_tooltip_text(Some("Reproducir o pausar (F10)"));

    let next = gtk::Button::from_icon_name("media-skip-forward-symbolic");
    next.add_css_class("flat");
    next.add_css_class("zen-control");
    next.set_tooltip_text(Some("Siguiente (Ctrl+→)"));

    row.append(&previous);
    row.append(&play);
    row.append(&next);

    let engine_prev = engine.clone();
    previous.connect_clicked(move |_| engine_prev.previous());

    let engine_next = engine.clone();
    next.connect_clicked(move |_| engine_next.next());

    let engine_play = engine.clone();
    let model_play = model.clone();
    play.connect_clicked(move |_| {
        if model_play.current_track().is_some() {
            engine_play.toggle();
        }
    });

    (row, play)
}
