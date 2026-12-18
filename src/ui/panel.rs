use std::cell::{Cell, RefCell};
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::path::PathBuf;
use std::rc::Rc;

use gtk::gdk;
use gtk::prelude::*;

use crate::app::state::{PlayerData, PlayerModel};
use crate::audio::AudioEngine;
use crate::library::model::Track;
use crate::settings::{LibrarySort, SettingsStore};
use crate::ui::cover_cell::CoverCell;
use crate::ui::lyrics_view::{LyricsStyle, LyricsView};
use crate::utils::time::format_clock;

type Reorder = Rc<dyn Fn(usize, usize)>;

/// Panel derecho con las pestañas Cola, Letras, Relacionado e Info.
pub struct Panel {
    pub root: gtk::Box,
    stack: adw::ViewStack,
    queue_list: gtk::ListBox,
    queue_stack: gtk::Stack,
    related_list: gtk::ListBox,
    related_stack: gtk::Stack,
    related_tracks: Rc<RefCell<Vec<Track>>>,
    lyrics: LyricsView,
    search: gtk::SearchEntry,
    sort: gtk::DropDown,
}

impl Panel {
    pub fn new(
        model: &PlayerModel,
        engine: &AudioEngine,
        settings: &SettingsStore,
        lyrics_online: Rc<Cell<bool>>,
    ) -> Self {
        let config = settings.get();
        let root = gtk::Box::new(gtk::Orientation::Vertical, 10);
        root.add_css_class("panel");
        root.set_hexpand(true);

        let stack = adw::ViewStack::new();
        stack.set_vexpand(true);

        // Pestañas de texto: se controlan a mano para que no muestren iconos
        // de relleno y para mantener el mismo aspecto en todos los temas.
        let top = gtk::Box::new(gtk::Orientation::Horizontal, 2);
        top.set_halign(gtk::Align::Start);
        top.set_margin_bottom(4);
        top.add_css_class("tabs");

        let mut tab_buttons: Vec<(&'static str, gtk::ToggleButton)> = Vec::new();
        let mut first_button: Option<gtk::ToggleButton> = None;
        for (name, label) in [
            ("queue", "Cola"),
            ("lyrics", "Letras"),
            ("related", "Relacionado"),
            ("info", "Info"),
        ] {
            let button = gtk::ToggleButton::with_label(label);
            button.add_css_class("tab-button");
            if let Some(first) = &first_button {
                button.set_group(Some(first));
            } else {
                first_button = Some(button.clone());
            }
            let stack_c = stack.clone();
            button.connect_toggled(move |button| {
                if button.is_active() {
                    stack_c.set_visible_child_name(name);
                }
            });
            top.append(&button);
            tab_buttons.push((name, button));
        }

        // -- Cola -----------------------------------------------------------
        let queue_list = gtk::ListBox::new();
        queue_list.set_selection_mode(gtk::SelectionMode::None);
        queue_list.add_css_class("queue-list");

        let queue_scroller = gtk::ScrolledWindow::new();
        queue_scroller.set_policy(gtk::PolicyType::Never, gtk::PolicyType::Automatic);
        queue_scroller.set_vexpand(true);
        queue_scroller.set_child(Some(&queue_list));

        let queue_stack = gtk::Stack::new();
        queue_stack.set_vexpand(true);
        queue_stack.add_named(&queue_scroller, Some("list"));
        queue_stack.add_named(
            &empty_state(
                "view-list-symbolic",
                "La cola está vacía",
                "Abre archivos de audio para empezar a reproducir.",
            ),
            Some("empty"),
        );
        queue_stack.set_visible_child_name("empty");

        stack.add_titled(&queue_stack, Some("queue"), "Cola");

        // -- Letras ---------------------------------------------------------
        let lyrics = LyricsView::new(
            model,
            lyrics_online,
            config.lyrics_offset_ms,
            LyricsStyle::Panel,
        );
        stack.add_titled(&lyrics.root, Some("lyrics"), "Letras");

        // -- Relacionado ----------------------------------------------------
        let related_list = gtk::ListBox::new();
        related_list.set_selection_mode(gtk::SelectionMode::None);
        related_list.add_css_class("queue-list");
        related_list.set_tooltip_text(Some(
            "Biblioteca completa. Al elegir una pista, pasa a la cola.",
        ));

        let related_scroller = gtk::ScrolledWindow::new();
        related_scroller.set_policy(gtk::PolicyType::Never, gtk::PolicyType::Automatic);
        related_scroller.set_vexpand(true);
        related_scroller.set_child(Some(&related_list));

        let related_stack = gtk::Stack::new();
        related_stack.set_vexpand(true);
        related_stack.add_named(&related_scroller, Some("list"));
        related_stack.add_named(
            &empty_state(
                "media-optical-symbolic",
                "Biblioteca vacía",
                "Añade una carpeta desde el menú o actualiza la biblioteca para ver canciones aquí.",
            ),
            Some("empty"),
        );
        related_stack.set_visible_child_name("empty");
        stack.add_titled(&related_stack, Some("related"), "Relacionado");

        // -- Info -----------------------------------------------------------
        let info_box = gtk::Box::new(gtk::Orientation::Vertical, 14);
        info_box.set_margin_start(6);
        info_box.set_margin_end(6);
        info_box.set_margin_top(6);
        let info_title = add_info_row(&info_box, "TÍTULO");
        let info_artist = add_info_row(&info_box, "ARTISTA");
        let info_album = add_info_row(&info_box, "ÁLBUM");
        let info_duration = add_info_row(&info_box, "DURACIÓN");
        let info_format = add_info_row(&info_box, "FORMATO");
        let info_path = add_info_row(&info_box, "RUTA");

        let info_scroller = gtk::ScrolledWindow::new();
        info_scroller.set_policy(gtk::PolicyType::Never, gtk::PolicyType::Automatic);
        info_scroller.set_vexpand(true);
        info_scroller.set_child(Some(&info_box));
        stack.add_titled(&info_scroller, Some("info"), "Info");

        // -- Búsqueda y orden de la biblioteca ------------------------------
        let search = gtk::SearchEntry::new();
        search.set_placeholder_text(Some("Buscar en la biblioteca"));
        search.set_hexpand(true);
        search.set_tooltip_text(Some("Filtra por título, artista o álbum"));

        let sort = gtk::DropDown::from_strings(&["Artista", "Título", "Álbum", "Duración"]);
        sort.set_tooltip_text(Some("Ordenar la biblioteca"));
        sort.set_selected(config.library_sort.index());
        sort.add_css_class("sort-dropdown");

        let filter_row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        filter_row.append(&search);
        filter_row.append(&sort);

        root.append(&top);
        root.append(&filter_row);
        root.append(&stack);

        // -- Actualización reactiva -----------------------------------------
        let list_c = queue_list.clone();
        let stack_c = queue_stack.clone();
        let i_title = info_title.clone();
        let i_artist = info_artist.clone();
        let i_album = info_album.clone();
        let i_duration = info_duration.clone();
        let i_format = info_format.clone();
        let i_path = info_path.clone();
        let last_signature = Rc::new(Cell::new((usize::MAX, usize::MAX, u64::MAX, u64::MAX)));
        let reorder: Rc<dyn Fn(usize, usize)> = {
            let model = model.clone();
            Rc::new(move |from, to| {
                model.move_queue_item(from, to);
            })
        };
        let reorder_c = reorder.clone();
        let related_list_c = related_list.clone();
        let related_stack_c = related_stack.clone();
        let related_tracks = Rc::new(RefCell::new(Vec::new()));
        let related_tracks_c = related_tracks.clone();
        let related_tracks_click = related_tracks.clone();
        let query = Rc::new(RefCell::new(String::new()));
        let sort_mode = Rc::new(Cell::new(config.library_sort));
        let related_signature = Rc::new(RefCell::new(
            None::<(Option<PathBuf>, u64, String, LibrarySort)>,
        ));

        // -- Búsqueda y orden -------------------------------------------------
        {
            let model = model.clone();
            let list = related_list.clone();
            let stack = related_stack.clone();
            let storage = related_tracks.clone();
            let query = query.clone();
            let sort_mode = sort_mode.clone();
            search.connect_search_changed(move |entry| {
                *query.borrow_mut() = entry.text().to_string();
                refresh_related(
                    &model,
                    &list,
                    &stack,
                    &storage,
                    &query.borrow(),
                    sort_mode.get(),
                );
            });
        }
        {
            let model = model.clone();
            let list = related_list.clone();
            let stack = related_stack.clone();
            let storage = related_tracks.clone();
            let query = query.clone();
            let sort_mode = sort_mode.clone();
            let settings = settings.clone();
            sort.connect_selected_notify(move |dropdown| {
                let mode = LibrarySort::from_index(dropdown.selected());
                sort_mode.set(mode);
                settings.mutate(|s| s.library_sort = mode);
                refresh_related(&model, &list, &stack, &storage, &query.borrow(), mode);
            });
        }

        let engine = engine.clone();
        let engine_related = engine.clone();
        queue_list.connect_row_activated(move |_, row| {
            let index = row.index();
            if index >= 0 {
                engine.play_index(index as usize);
            }
        });

        let model_related = model.clone();
        related_list.connect_row_activated(move |_, row| {
            let index: usize = row.widget_name().parse().unwrap_or(usize::MAX);
            let tracks = related_tracks_click.borrow().clone();
            if index < tracks.len() {
                model_related.set_queue(tracks, index);
                engine_related.play_index(index);
            }
        });

        model.subscribe(move |data| {
            let signature = (
                data.queue.len(),
                data.queue.current_index().unwrap_or(usize::MAX),
                data.duration.map(|d| d as u64).unwrap_or(0),
                tracks_fingerprint(data.queue.tracks()),
            );
            if last_signature.get() != signature {
                last_signature.set(signature);
                rebuild_queue(&list_c, data, &reorder_c);
                stack_c.set_visible_child_name(if data.queue.is_empty() {
                    "empty"
                } else {
                    "list"
                });
            }
            let related_sig = (
                data.current().map(|track| track.path.clone()),
                tracks_fingerprint(&data.library),
                query.borrow().clone(),
                sort_mode.get(),
            );
            let related_changed = {
                let mut last = related_signature.borrow_mut();
                if last.as_ref() != Some(&related_sig) {
                    *last = Some(related_sig);
                    true
                } else {
                    false
                }
            };
            if related_changed {
                let tracks = compute_related(data, &query.borrow(), sort_mode.get());
                *related_tracks_c.borrow_mut() = tracks.clone();
                rebuild_related(&related_list_c, &related_stack_c, &tracks, sort_mode.get());
            }

            update_info(
                &i_title,
                &i_artist,
                &i_album,
                &i_duration,
                &i_format,
                &i_path,
                data,
            );
        });

        // Hook de desarrollo para capturas: `LIRA_TAB=related` abre esa pestaña.
        let initial_tab = std::env::var("LIRA_TAB")
            .ok()
            .filter(|tab| matches!(tab.as_str(), "queue" | "lyrics" | "related" | "info"))
            .unwrap_or_else(|| "queue".to_string());
        if let Some((_, button)) = tab_buttons.iter().find(|(name, _)| *name == initial_tab) {
            button.set_active(true);
        }
        stack.set_visible_child_name(&initial_tab);

        Self {
            root,
            stack,
            queue_list,
            queue_stack,
            related_list,
            related_stack,
            related_tracks,
            lyrics,
            search,
            sort,
        }
    }

    pub fn show_queue(&self) {
        self.stack.set_visible_child_name("queue");
    }

    pub fn show_lyrics(&self) {
        self.stack.set_visible_child_name("lyrics");
    }

    /// Campos expuestos para pruebas de UI.
    #[allow(dead_code)]
    pub fn lyrics_line_count(&self) -> usize {
        self.lyrics.line_count()
    }

    #[allow(dead_code)]
    pub fn queue_widgets(&self) -> (&gtk::ListBox, &gtk::Stack) {
        (&self.queue_list, &self.queue_stack)
    }

    #[allow(dead_code)]
    pub fn related_widgets(&self) -> (&gtk::ListBox, &gtk::Stack) {
        (&self.related_list, &self.related_stack)
    }

    #[allow(dead_code)]
    pub fn related_tracks(&self) -> Vec<Track> {
        self.related_tracks.borrow().clone()
    }

    #[allow(dead_code)]
    pub fn filter_widgets(&self) -> (&gtk::SearchEntry, &gtk::DropDown) {
        (&self.search, &self.sort)
    }
}

fn refresh_related(
    model: &PlayerModel,
    list: &gtk::ListBox,
    stack: &gtk::Stack,
    storage: &Rc<RefCell<Vec<Track>>>,
    query: &str,
    sort: LibrarySort,
) {
    let data = model.snapshot();
    let tracks = compute_related(&data, query, sort);
    *storage.borrow_mut() = tracks.clone();
    rebuild_related(list, stack, &tracks, sort);
}

fn rebuild_queue(list: &gtk::ListBox, data: &PlayerData, reorder: &Reorder) {
    while let Some(child) = list.first_child() {
        list.remove(&child);
    }
    for (index, track) in data.queue.tracks().iter().enumerate() {
        let row = track_row(
            track,
            "Reproducir esta pista",
            data.queue.current_index() == Some(index),
            Some((index, reorder.clone())),
        );
        list.append(&row);
    }
}

fn track_row(
    track: &Track,
    tooltip: &str,
    current: bool,
    reorder: Option<(usize, Reorder)>,
) -> gtk::ListBoxRow {
    let row = gtk::ListBoxRow::new();
    row.set_activatable(true);
    row.set_tooltip_text(Some(tooltip));

    let hbox = gtk::Box::new(gtk::Orientation::Horizontal, 10);
    hbox.add_css_class("queue-row");
    if current {
        hbox.add_css_class("current");
    }

    if let Some((index, reorder)) = reorder {
        let source = gtk::DragSource::new();
        source.set_actions(gdk::DragAction::MOVE);
        source.connect_prepare(move |_, _, _| {
            Some(gdk::ContentProvider::for_value(&(index as u32).to_value()))
        });
        row.add_controller(source);

        let target = gtk::DropTarget::new(glib::Type::U32, gdk::DragAction::MOVE);
        target.connect_drop(move |_, value, _, _| {
            let Ok(from) = value.get::<u32>() else {
                return false;
            };
            reorder(from as usize, index);
            true
        });
        row.add_controller(target);
    }

    // La carátula se carga cuando la fila se hace visible. Así una cola
    // grande no bloquea la interfaz al reconstruirse.
    let cover = Rc::new(CoverCell::new(40));
    if let Some(path) = track.cover_path.clone() {
        let cover_lazy = cover.clone();
        row.connect_map(move |_| cover_lazy.set_cover(Some(&path)));
    } else {
        cover.root.set_tooltip_text(Some("Sin carátula"));
    }
    hbox.append(&cover.root);

    let text = gtk::Box::new(gtk::Orientation::Vertical, 1);
    text.set_hexpand(true);
    text.set_valign(gtk::Align::Center);

    let title = gtk::Label::new(Some(&track.title));
    title.set_xalign(0.0);
    title.set_ellipsize(gtk::pango::EllipsizeMode::End);
    title.add_css_class("title-md");

    let artist = gtk::Label::new(Some(&track.subtitle()));
    artist.set_xalign(0.0);
    artist.set_ellipsize(gtk::pango::EllipsizeMode::End);
    artist.add_css_class("dim");
    artist.add_css_class("small");

    text.append(&title);
    text.append(&artist);

    let duration = gtk::Label::new(Some(
        &track
            .duration
            .map(|d| format_clock(d.as_secs_f64()))
            .unwrap_or_else(|| "--:--".into()),
    ));
    duration.add_css_class("dim");
    duration.add_css_class("small");
    duration.set_valign(gtk::Align::Center);

    hbox.append(&text);
    hbox.append(&duration);
    row.set_child(Some(&hbox));
    row
}

/// Huella estable para reconstruir filas cuando cambian metadatos aunque el
/// número de pistas siga siendo el mismo (por ejemplo tras un escaneo).
fn tracks_fingerprint(tracks: &[Track]) -> u64 {
    let mut hasher = DefaultHasher::new();
    for track in tracks {
        track.path.hash(&mut hasher);
        track.title.hash(&mut hasher);
        track.artist.hash(&mut hasher);
        track.album.hash(&mut hasher);
        track.duration.hash(&mut hasher);
        track.cover_path.hash(&mut hasher);
        track.favorite.hash(&mut hasher);
    }
    hasher.finish()
}

/// Biblioteca filtrada por búsqueda. Sin búsqueda se muestra completa para
/// que una carpeta recién añadida sea visible sin tener que adivinar la pista
/// actual.
fn compute_related(data: &PlayerData, query: &str, sort: LibrarySort) -> Vec<Track> {
    let needle = query.trim().to_lowercase();
    let mut tracks: Vec<Track> = if needle.is_empty() {
        data.library.clone()
    } else {
        data.library
            .iter()
            .filter(|track| {
                track.title.to_lowercase().contains(&needle)
                    || track.artist.to_lowercase().contains(&needle)
                    || track.album.to_lowercase().contains(&needle)
            })
            .cloned()
            .collect()
    };

    sort_tracks(&mut tracks, sort);
    tracks.truncate(250);
    tracks
}

fn sort_tracks(tracks: &mut [Track], sort: LibrarySort) {
    match sort {
        LibrarySort::Artist => tracks.sort_by_cached_key(|track| {
            (
                track.artist.to_lowercase(),
                track.album.to_lowercase(),
                track.track_no.unwrap_or(0),
                track.title.to_lowercase(),
            )
        }),
        LibrarySort::Title => tracks
            .sort_by_cached_key(|track| (track.title.to_lowercase(), track.artist.to_lowercase())),
        LibrarySort::Album => tracks.sort_by_cached_key(|track| {
            (
                track.album.to_lowercase(),
                track.track_no.unwrap_or(0),
                track.title.to_lowercase(),
            )
        }),
        LibrarySort::Duration => tracks.sort_by_cached_key(|track| {
            (
                track.duration.map(|d| d.as_secs()).unwrap_or(u64::MAX),
                track.title.to_lowercase(),
            )
        }),
    }
}

fn rebuild_related(list: &gtk::ListBox, stack: &gtk::Stack, tracks: &[Track], sort: LibrarySort) {
    while let Some(child) = list.first_child() {
        list.remove(&child);
    }
    let mut last_group = String::new();
    for (index, track) in tracks.iter().enumerate() {
        let group = match sort {
            LibrarySort::Artist => track.artist_or_default().to_string(),
            LibrarySort::Album => track.album_or_default().to_string(),
            LibrarySort::Title | LibrarySort::Duration => String::new(),
        };
        if !group.is_empty() && group != last_group {
            let header = gtk::ListBoxRow::new();
            header.set_activatable(false);
            header.set_selectable(false);
            let label = gtk::Label::new(Some(&group));
            label.add_css_class("group-header");
            label.set_xalign(0.0);
            label.set_ellipsize(gtk::pango::EllipsizeMode::End);
            header.set_child(Some(&label));
            list.append(&header);
            last_group = group;
        }

        let row = track_row(
            track,
            "Reproducir y continuar con estas pistas",
            false,
            None,
        );
        row.set_widget_name(&index.to_string());
        list.append(&row);
    }
    stack.set_visible_child_name(if tracks.is_empty() { "empty" } else { "list" });
}

fn update_info(
    title: &gtk::Label,
    artist: &gtk::Label,
    album: &gtk::Label,
    duration: &gtk::Label,
    format: &gtk::Label,
    path: &gtk::Label,
    data: &PlayerData,
) {
    match data.current() {
        Some(track) => {
            title.set_text(&track.title);
            artist.set_text(track.artist_or_default());
            album.set_text(track.album_or_default());
            duration.set_text(&track_time_label(track, data));
            format.set_text(&format_label(track));
            path.set_text(&track.path.display().to_string());
        }
        None => {
            for label in [title, artist, album, duration, format, path] {
                label.set_text("—");
            }
        }
    }
}

fn track_time_label(track: &Track, data: &PlayerData) -> String {
    track
        .duration
        .map(|d| format_clock(d.as_secs_f64()))
        .or(data.duration.map(format_clock))
        .unwrap_or_else(|| "Desconocida".into())
}

fn format_label(track: &Track) -> String {
    track
        .path
        .extension()
        .map(|e| e.to_string_lossy().to_ascii_uppercase())
        .unwrap_or_else(|| "Desconocido".into())
}

fn add_info_row(container: &gtk::Box, caption: &str) -> gtk::Label {
    let caption_label = gtk::Label::new(Some(caption));
    caption_label.add_css_class("caption");
    caption_label.add_css_class("dim");
    caption_label.set_halign(gtk::Align::Start);

    let value = gtk::Label::new(Some("—"));
    value.set_xalign(0.0);
    value.set_wrap(true);
    value.set_selectable(true);

    let row = gtk::Box::new(gtk::Orientation::Vertical, 2);
    row.append(&caption_label);
    row.append(&value);
    container.append(&row);
    value
}

fn empty_state(icon: &str, title: &str, body: &str) -> gtk::Box {
    let container = gtk::Box::new(gtk::Orientation::Vertical, 8);
    container.set_valign(gtk::Align::Center);
    container.set_halign(gtk::Align::Center);
    container.set_margin_start(24);
    container.set_margin_end(24);

    let image = gtk::Image::from_icon_name(icon);
    image.set_pixel_size(32);
    image.add_css_class("dim");

    let title_label = gtk::Label::new(Some(title));
    title_label.add_css_class("empty-title");

    let body_label = gtk::Label::new(Some(body));
    body_label.add_css_class("dim");
    body_label.set_wrap(true);
    body_label.set_justify(gtk::Justification::Center);
    body_label.set_max_width_chars(42);

    container.append(&image);
    container.append(&title_label);
    container.append(&body_label);
    container
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::playlist::queue::PlayQueue;

    fn track(path: &str, artist: &str, album: &str) -> Track {
        let mut track = Track::from_path(std::path::Path::new(path));
        track.artist = artist.into();
        track.album = album.into();
        track
    }

    fn data_with(current: Option<&Track>, library: Vec<Track>) -> PlayerData {
        let mut queue = PlayQueue::new();
        if let Some(track) = current {
            queue.set_tracks(vec![track.clone()], 0);
        }
        PlayerData {
            queue,
            playing: false,
            position: 0.0,
            duration: None,
            volume: 1.0,
            muted: false,
            error: None,
            library,
        }
    }

    #[test]
    fn library_shows_all_tracks_when_not_searching() {
        let current = track("/a/1.mp3", "Laufey", "Bewitched");
        let library = vec![
            current.clone(),
            track("/a/2.mp3", "Laufey", "Everything I Know"),
            track("/a/3.mp3", "Otro", "Bewitched"),
            track("/a/4.mp3", "Otro", "Otro álbum"),
        ];
        let related = compute_related(&data_with(Some(&current), library), "", LibrarySort::Artist);
        assert_eq!(related.len(), 4);
    }

    #[test]
    fn related_without_current_shows_library() {
        let library = vec![track("/a/1.mp3", "A", "X"), track("/a/2.mp3", "B", "Y")];
        let related = compute_related(&data_with(None, library.clone()), "", LibrarySort::Artist);
        assert_eq!(related, library);
    }

    #[test]
    fn search_filters_whole_library_and_includes_current() {
        let current = track("/a/1.mp3", "Laufey", "Bewitched");
        let library = vec![
            current.clone(),
            track("/a/2.mp3", "Laufey", "Everything I Know"),
            track("/a/3.mp3", "Otro", "Bewitched"),
        ];
        let found = compute_related(
            &data_with(Some(&current), library),
            "laufey",
            LibrarySort::Title,
        );
        assert_eq!(found.len(), 2);
        assert_eq!(found[0].path, std::path::PathBuf::from("/a/1.mp3"));
    }

    #[test]
    fn sort_by_album_uses_track_number() {
        let mut first = track("/a/1.mp3", "A", "Álbum");
        first.track_no = Some(2);
        first.title = "Segunda".into();
        let mut second = track("/a/2.mp3", "A", "Álbum");
        second.track_no = Some(1);
        second.title = "Primera".into();
        let sorted = compute_related(
            &data_with(None, vec![first, second]),
            "",
            LibrarySort::Album,
        );
        assert_eq!(sorted[0].title, "Primera");
        assert_eq!(sorted[1].title, "Segunda");
    }

    #[test]
    fn library_ignores_empty_tags_for_filtering() {
        let current = track("/a/1.mp3", "", "");
        let library = vec![current.clone(), track("/a/2.mp3", "", "")];
        let related = compute_related(&data_with(Some(&current), library), "", LibrarySort::Artist);
        assert_eq!(related.len(), 2);
        assert!(
            compute_related(&data_with(Some(&current), vec![]), "", LibrarySort::Artist).is_empty()
        );
    }
}
