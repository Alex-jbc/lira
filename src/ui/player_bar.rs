use std::cell::Cell;
use std::rc::Rc;

use gtk::prelude::*;

use crate::app::state::PlayerModel;
use crate::audio::AudioEngine;
use crate::ui::cover_cell::CoverCell;
use crate::utils::time::format_clock;

/// Barra inferior persistente: progreso, transporte, pista actual y volumen.
pub struct PlayerBar {
    pub root: gtk::Box,
}

impl PlayerBar {
    pub fn new(
        model: &PlayerModel,
        engine: &AudioEngine,
        on_queue: Rc<dyn Fn()>,
        on_open: Rc<dyn Fn()>,
    ) -> Self {
        let root = gtk::Box::new(gtk::Orientation::Vertical, 6);
        root.add_css_class("player-bar");

        // -- Progreso: tiempo actual, barra y duración ----------------------
        let progress = gtk::Box::new(gtk::Orientation::Horizontal, 10);

        let elapsed = gtk::Label::new(Some("0:00"));
        elapsed.add_css_class("small");
        elapsed.add_css_class("dim");
        elapsed.set_width_chars(5);
        elapsed.set_xalign(1.0);

        let seek = gtk::Scale::with_range(gtk::Orientation::Horizontal, 0.0, 1.0, 0.005);
        seek.add_css_class("seek");
        seek.set_draw_value(false);
        seek.set_hexpand(true);
        seek.set_valign(gtk::Align::Center);
        seek.set_tooltip_text(Some("Posición de reproducción"));

        let total = gtk::Label::new(Some("0:00"));
        total.add_css_class("small");
        total.add_css_class("dim");
        total.set_width_chars(5);
        total.set_xalign(0.0);

        progress.append(&elapsed);
        progress.append(&seek);
        progress.append(&total);
        root.append(&progress);

        // -- Controles ------------------------------------------------------
        let controls = gtk::Box::new(gtk::Orientation::Horizontal, 10);
        root.append(&controls);

        let previous = gtk::Button::from_icon_name("media-skip-backward-symbolic");
        previous.add_css_class("flat");
        previous.set_tooltip_text(Some("Anterior (Ctrl+←)"));

        let play = gtk::Button::from_icon_name("media-playback-start-symbolic");
        play.add_css_class("play-button");
        play.set_tooltip_text(Some("Reproducir o pausar (F10)"));

        let next = gtk::Button::from_icon_name("media-skip-forward-symbolic");
        next.add_css_class("flat");
        next.set_tooltip_text(Some("Siguiente (Ctrl+→)"));

        // Portada pequeña, con icono centrado cuando no hay carátula.
        let cover = CoverCell::new(40);
        cover.root.set_margin_start(6);

        let title = gtk::Label::new(Some("Sin reproducción"));
        title.set_xalign(0.0);
        title.set_ellipsize(gtk::pango::EllipsizeMode::End);
        title.add_css_class("title-md");
        title.set_max_width_chars(24);

        let artist = gtk::Label::new(None);
        artist.set_xalign(0.0);
        artist.set_ellipsize(gtk::pango::EllipsizeMode::End);
        artist.add_css_class("dim");
        artist.add_css_class("small");
        artist.set_max_width_chars(28);

        let track_box = gtk::Box::new(gtk::Orientation::Vertical, 1);
        track_box.set_valign(gtk::Align::Center);
        track_box.set_margin_start(4);
        track_box.append(&title);
        track_box.append(&artist);

        let spacer = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        spacer.set_hexpand(true);

        // -- Volumen -------------------------------------------------------
        let volume_button = gtk::MenuButton::builder()
            .icon_name("audio-volume-high-symbolic")
            .tooltip_text("Volumen")
            .build();
        volume_button.add_css_class("flat");

        let volume_scale = gtk::Scale::with_range(gtk::Orientation::Horizontal, 0.0, 1.0, 0.01);
        volume_scale.set_draw_value(false);
        volume_scale.set_size_request(160, -1);

        let mute_button = gtk::Button::with_label("Silenciar");
        mute_button.add_css_class("flat");
        mute_button.set_halign(gtk::Align::Start);

        let popover_box = gtk::Box::new(gtk::Orientation::Vertical, 8);
        popover_box.set_margin_top(12);
        popover_box.set_margin_bottom(12);
        popover_box.set_margin_start(12);
        popover_box.set_margin_end(12);
        popover_box.append(&volume_scale);
        popover_box.append(&mute_button);

        let popover = gtk::Popover::new();
        popover.set_child(Some(&popover_box));
        volume_button.set_popover(Some(&popover));

        let shuffle = gtk::ToggleButton::new();
        shuffle.set_icon_name("media-playlist-shuffle-symbolic");
        shuffle.add_css_class("flat");
        shuffle.set_tooltip_text(Some("Aleatorio (Ctrl+S)"));

        let repeat = gtk::Button::from_icon_name("media-playlist-repeat-symbolic");
        repeat.add_css_class("flat");
        repeat.set_tooltip_text(Some("Repetir (Ctrl+R)"));

        let favorite = gtk::Button::from_icon_name("non-starred-symbolic");
        favorite.add_css_class("flat");
        favorite.set_tooltip_text(Some("Marcar o quitar de favoritos"));

        let queue = gtk::Button::from_icon_name("view-list-symbolic");
        queue.add_css_class("flat");
        queue.set_tooltip_text(Some("Cola de reproducción"));

        controls.append(&previous);
        controls.append(&play);
        controls.append(&next);
        controls.append(&cover.root);
        controls.append(&track_box);
        controls.append(&favorite);
        controls.append(&spacer);
        controls.append(&volume_button);
        controls.append(&shuffle);
        controls.append(&repeat);
        controls.append(&queue);

        // -- Acciones ------------------------------------------------------
        let engine_next = engine.clone();
        next.connect_clicked(move |_| engine_next.next());

        let engine_prev = engine.clone();
        previous.connect_clicked(move |_| engine_prev.previous());

        let model_play = model.clone();
        let engine_play = engine.clone();
        let open_cb = on_open.clone();
        play.connect_clicked(move |_| {
            if model_play.current_track().is_some() {
                engine_play.toggle();
            } else {
                open_cb();
            }
        });

        let queue_cb = on_queue.clone();
        queue.connect_clicked(move |_| queue_cb());

        favorite.connect_clicked(move |button| {
            let _ = button.activate_action("win.toggle-favorite", None);
        });

        let engine_volume = engine.clone();
        let guard = Rc::new(Cell::new(false));
        let guard_c = guard.clone();
        volume_scale.connect_value_changed(move |scale| {
            if !guard_c.get() {
                engine_volume.set_volume(scale.value());
            }
        });

        let engine_mute = engine.clone();
        mute_button.connect_clicked(move |_| engine_mute.toggle_mute());

        let model_shuffle = model.clone();
        shuffle.connect_clicked(move |_| {
            model_shuffle.toggle_shuffle();
        });

        let model_repeat = model.clone();
        repeat.connect_clicked(move |_| {
            model_repeat.cycle_repeat();
        });

        // -- Sincronización con el modelo ----------------------------------
        let initial = model.snapshot();
        volume_scale.set_value(initial.volume);
        shuffle.set_active(initial.queue.shuffle());
        repeat.set_icon_name(initial.queue.repeat().icon_name());
        repeat.set_tooltip_text(Some(initial.queue.repeat().label()));
        volume_button.set_icon_name(volume_icon(initial.volume, initial.muted));
        total.set_text(&initial.duration_label());

        let play_c = play.clone();
        let title_c = title.clone();
        let artist_c = artist.clone();
        let total_c = total.clone();
        let shuffle_c = shuffle.clone();
        let repeat_c = repeat.clone();
        let favorite_c = favorite.clone();
        let volume_button_c = volume_button.clone();
        let volume_scale_c = volume_scale.clone();
        let mute_button_c = mute_button.clone();
        let guard_model = guard.clone();

        model.subscribe(move |data| {
            play_c.set_icon_name(if data.playing {
                "media-playback-pause-symbolic"
            } else {
                "media-playback-start-symbolic"
            });
            play_c.set_tooltip_text(Some(if data.playing {
                "Pausar (F10)"
            } else {
                "Reproducir (F10)"
            }));

            match data.current() {
                Some(track) => {
                    title_c.set_text(&track.title);
                    artist_c.set_text(&track.subtitle());
                    cover.set_cover(track.cover_path.as_deref());
                    favorite_c.set_icon_name(if track.favorite {
                        "starred-symbolic"
                    } else {
                        "non-starred-symbolic"
                    });
                }
                None => {
                    title_c.set_text("Sin reproducción");
                    artist_c.set_text("");
                    cover.set_cover(None);
                    favorite_c.set_icon_name("non-starred-symbolic");
                }
            }

            total_c.set_text(&data.duration_label());

            if shuffle_c.is_active() != data.queue.shuffle() {
                shuffle_c.set_active(data.queue.shuffle());
            }
            let repeat_icon = data.queue.repeat().icon_name();
            repeat_c.set_icon_name(repeat_icon);
            repeat_c.set_tooltip_text(Some(data.queue.repeat().label()));

            if (volume_scale_c.value() - data.volume).abs() > 0.001 {
                guard_model.set(true);
                volume_scale_c.set_value(data.volume);
                guard_model.set(false);
            }
            volume_button_c.set_icon_name(volume_icon(data.volume, data.muted));
            mute_button_c.set_label(if data.muted {
                "Activar sonido"
            } else {
                "Silenciar"
            });
        });

        let seek_c = seek.clone();
        let elapsed_c = elapsed.clone();
        let total_pos_c = total.clone();
        let guard_seek = Rc::new(Cell::new(false));
        let guard_seek_c = guard_seek.clone();
        model.subscribe_position(move |position, duration| {
            guard_seek_c.set(true);
            let fraction = match duration {
                Some(total) if total > 0.0 => (position / total).clamp(0.0, 1.0),
                _ => 0.0,
            };
            seek_c.set_value(fraction);
            guard_seek_c.set(false);
            elapsed_c.set_text(&format_clock(position));
            total_pos_c.set_text(&duration.map(format_clock).unwrap_or_else(|| "--:--".into()));
        });

        let engine_seek = engine.clone();
        seek.connect_change_value(move |_, _, value| {
            if !guard_seek.get() {
                engine_seek.seek_fraction(value);
            }
            glib::Propagation::Proceed
        });

        Self { root }
    }
}

pub(crate) fn volume_icon(volume: f64, muted: bool) -> &'static str {
    if muted || volume <= 0.001 {
        "audio-volume-muted-symbolic"
    } else if volume < 0.33 {
        "audio-volume-low-symbolic"
    } else if volume < 0.66 {
        "audio-volume-medium-symbolic"
    } else {
        "audio-volume-high-symbolic"
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn volume_icon_reflects_state() {
        assert_eq!(volume_icon(0.0, false), "audio-volume-muted-symbolic");
        assert_eq!(volume_icon(0.8, true), "audio-volume-muted-symbolic");
        assert_eq!(volume_icon(0.1, false), "audio-volume-low-symbolic");
        assert_eq!(volume_icon(0.5, false), "audio-volume-medium-symbolic");
        assert_eq!(volume_icon(1.0, false), "audio-volume-high-symbolic");
    }
}
