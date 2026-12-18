use std::cell::Cell;
use std::rc::Rc;

use gtk::prelude::*;

use crate::app::state::PlayerModel;
use crate::ui::rotating_cover::RotatingCover;

/// Panel izquierdo: portada, título, artista/álbum y acciones contextuales.
pub struct NowPlaying {
    pub root: gtk::Box,
}

impl NowPlaying {
    pub fn new(
        model: &PlayerModel,
        rotation_secs: Rc<Cell<u32>>,
        on_queue: Rc<dyn Fn()>,
        on_lyrics: Rc<dyn Fn()>,
    ) -> Self {
        let root = gtk::Box::new(gtk::Orientation::Vertical, 0);
        root.set_width_request(340);
        root.set_valign(gtk::Align::Center);
        root.set_halign(gtk::Align::Fill);

        let cover = RotatingCover::new(300, rotation_secs);
        cover.root.set_margin_bottom(24);
        root.append(&cover.root);

        let title = gtk::Label::new(Some("Sin reproducción"));
        title.add_css_class("title-xl");
        title.set_justify(gtk::Justification::Center);
        title.set_wrap(true);
        title.set_max_width_chars(24);
        title.set_ellipsize(gtk::pango::EllipsizeMode::End);

        let subtitle = gtk::Label::new(Some("Abre archivos de audio para empezar"));
        subtitle.add_css_class("dim");
        subtitle.add_css_class("small");
        subtitle.set_justify(gtk::Justification::Center);
        subtitle.set_wrap(true);
        subtitle.set_max_width_chars(30);
        subtitle.set_margin_top(4);

        root.append(&title);
        root.append(&subtitle);

        let actions = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        actions.set_halign(gtk::Align::Center);
        actions.set_margin_top(18);

        let queue_button = icon_button("view-list-symbolic", "Cola de reproducción");
        let queue_cb = on_queue.clone();
        queue_button.connect_clicked(move |_| queue_cb());

        let lyrics_button = icon_button("text-x-generic-symbolic", "Letra de la canción");
        let lyrics_cb = on_lyrics.clone();
        lyrics_button.connect_clicked(move |_| lyrics_cb());

        actions.append(&queue_button);
        actions.append(&lyrics_button);
        root.append(&actions);

        let title_c = title.clone();
        let subtitle_c = subtitle.clone();
        model.subscribe(move |data| match data.current() {
            Some(track) => {
                title_c.set_text(&track.title);
                subtitle_c.set_text(&track.subtitle());
                cover.set_cover(track.cover_path.as_deref());
            }
            None => {
                title_c.set_text("Sin reproducción");
                subtitle_c.set_text("Abre archivos de audio para empezar");
                cover.set_cover(None);
            }
        });

        Self { root }
    }
}

fn icon_button(icon: &str, tooltip: &str) -> gtk::Button {
    let button = gtk::Button::from_icon_name(icon);
    button.add_css_class("flat");
    button.set_tooltip_text(Some(tooltip));
    button
}
