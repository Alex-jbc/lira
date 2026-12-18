use std::cell::{Cell, RefCell};
use std::rc::Rc;

use adw::prelude::*;

use crate::app::application::open_files_dialog;
use crate::app::state::PlayerModel;
use crate::audio::AudioEngine;
use crate::settings::{SettingsStore, ThemeMode};
use crate::ui::now_playing::NowPlaying;
use crate::ui::panel::Panel;
use crate::ui::player_bar::PlayerBar;
use crate::ui::theme;
use crate::ui::widget::WidgetView;
use crate::ui::zen::ZenView;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ZenMode {
    Off,
    Window,
    Fullscreen,
}

const NORMAL_MIN_WIDTH: i32 = 900;
const NORMAL_MIN_HEIGHT: i32 = 600;
const ZEN_WINDOW_WIDTH: i32 = 420;
const ZEN_WINDOW_HEIGHT: i32 = 600;
const ZEN_WINDOW_COVER: i32 = 300;

pub struct MainWindow {
    pub window: adw::ApplicationWindow,
    pub zen_mode: Rc<Cell<ZenMode>>,
    /// La ventana principal se ocultó al arrancar en modo widget.
    pub widget_started: bool,
}

pub fn build(
    app: &adw::Application,
    model: PlayerModel,
    engine: AudioEngine,
    settings: SettingsStore,
) -> MainWindow {
    let config = settings.get();
    let window = adw::ApplicationWindow::builder()
        .application(app)
        .title("Lira")
        .default_width(config.window_width)
        .default_height(config.window_height)
        .build();
    window.set_size_request(NORMAL_MIN_WIDTH, NORMAL_MIN_HEIGHT);

    let rotation_secs = Rc::new(Cell::new(config.rotation_secs));
    let lyrics_online = Rc::new(Cell::new(config.lyrics_online));
    let dynamic_color = Rc::new(Cell::new(config.dynamic_color));
    let zen_mode = Rc::new(Cell::new(ZenMode::Off));
    let translucent = Rc::new(Cell::new(config.translucent));

    // -- Cabecera ----------------------------------------------------------
    let header = adw::HeaderBar::new();

    let caption = gtk::Label::new(Some("REPRODUCIENDO"));
    caption.add_css_class("caption");
    caption.add_css_class("dim");

    let header_track = gtk::Label::new(Some("—"));
    header_track.add_css_class("caption");

    let header_box = gtk::Box::new(gtk::Orientation::Vertical, 1);
    header_box.set_valign(gtk::Align::Center);
    header_box.set_halign(gtk::Align::Center);
    header_box.append(&caption);
    header_box.append(&header_track);
    header.set_title_widget(Some(&header_box));

    // -- Menú --------------------------------------------------------------
    let menu = gio::Menu::new();

    let theme_menu = gio::Menu::new();
    for mode in ThemeMode::ALL {
        let item = gio::MenuItem::new(Some(mode.label()), None);
        item.set_action_and_target_value(Some("win.theme"), Some(&mode.as_str().to_variant()));
        theme_menu.append_item(&item);
    }
    let theme_item = gio::MenuItem::new(Some("Tema"), None);
    theme_item.set_submenu(Some(&theme_menu));
    menu.append_item(&theme_item);

    let rotation_menu = gio::Menu::new();
    for (seconds, label) in [
        (0u32, "Sin giro"),
        (10, "10 s por vuelta"),
        (20, "20 s por vuelta"),
        (30, "30 s por vuelta"),
        (60, "60 s por vuelta"),
    ] {
        let item = gio::MenuItem::new(Some(label), None);
        item.set_action_and_target_value(Some("win.rotation"), Some(&seconds.to_variant()));
        rotation_menu.append_item(&item);
    }
    let rotation_item = gio::MenuItem::new(Some("Velocidad de giro"), None);
    rotation_item.set_submenu(Some(&rotation_menu));
    menu.append_item(&rotation_item);

    let lyrics_online_item = gio::MenuItem::new(Some("Letras en línea (LRCLIB)"), None);
    lyrics_online_item.set_action_and_target_value(Some("win.lyrics-online"), None);
    menu.append_item(&lyrics_online_item);

    let dynamic_color_item = gio::MenuItem::new(Some("Color dinámico de portada"), None);
    dynamic_color_item.set_action_and_target_value(Some("win.dynamic-color"), None);
    menu.append_item(&dynamic_color_item);

    let translucent_item = gio::MenuItem::new(Some("Transparencia en zen y widget"), None);
    translucent_item.set_action_and_target_value(Some("win.translucent"), None);
    menu.append_item(&translucent_item);

    let widget_label = if cfg!(windows) {
        "Modo widget · Siempre encima"
    } else {
        "Modo widget"
    };
    let widget_item = gio::MenuItem::new(Some(widget_label), None);
    widget_item.set_action_and_target_value(Some("win.widget"), None);
    menu.append_item(&widget_item);

    let zen_menu = gio::Menu::new();
    let zen_window_item = gio::MenuItem::new(Some("Ventana zen"), None);
    zen_window_item.set_action_and_target_value(Some("win.zen-window"), None);
    zen_menu.append_item(&zen_window_item);
    let zen_fullscreen_item = gio::MenuItem::new(Some("Pantalla completa zen"), None);
    zen_fullscreen_item.set_action_and_target_value(Some("win.zen-fullscreen"), None);
    zen_menu.append_item(&zen_fullscreen_item);
    let zen_exit_item = gio::MenuItem::new(Some("Salir del modo zen"), None);
    zen_exit_item.set_action_and_target_value(Some("win.exit-zen"), None);
    zen_menu.append_item(&zen_exit_item);
    let zen_item = gio::MenuItem::new(Some("Modo zen"), None);
    zen_item.set_submenu(Some(&zen_menu));
    menu.append_item(&zen_item);

    menu.append(Some("Abrir archivos…"), Some("app.open-files"));
    menu.append(Some("Abrir carpeta…"), Some("app.open-folder"));
    menu.append(
        Some("Añadir carpeta a la biblioteca…"),
        Some("app.add-folder"),
    );
    menu.append(Some("Actualizar biblioteca"), Some("app.refresh-library"));
    menu.append(Some("Salir"), Some("app.quit"));

    let menu_button = gtk::MenuButton::builder()
        .icon_name("open-menu-symbolic")
        .menu_model(&menu)
        .tooltip_text("Menú de la aplicación")
        .build();
    menu_button.add_css_class("flat");
    header.pack_end(&menu_button);

    // -- Paneles -----------------------------------------------------------
    let panel = Rc::new(Panel::new(
        &model,
        &engine,
        &settings,
        lyrics_online.clone(),
    ));

    let panel_queue = panel.clone();
    let on_queue: Rc<dyn Fn()> = Rc::new(move || panel_queue.show_queue());

    let panel_lyrics = panel.clone();
    let on_lyrics: Rc<dyn Fn()> = Rc::new(move || panel_lyrics.show_lyrics());

    let on_open: Rc<dyn Fn()> = {
        let model = model.clone();
        let engine = engine.clone();
        Rc::new(glib::clone!(
            #[weak]
            window,
            move || open_files_dialog(&window, &model, &engine)
        ))
    };

    let now_playing = NowPlaying::new(
        &model,
        rotation_secs.clone(),
        on_queue.clone(),
        on_lyrics.clone(),
    );
    let player_bar = PlayerBar::new(&model, &engine, on_queue, on_open.clone());

    let main = gtk::Box::new(gtk::Orientation::Horizontal, 28);
    main.set_vexpand(true);
    main.append(&now_playing.root);
    main.append(&panel.root);

    // -- Aviso de errores --------------------------------------------------
    let banner_label = gtk::Label::new(None);
    banner_label.set_wrap(true);
    banner_label.set_xalign(0.0);
    banner_label.set_hexpand(true);

    let banner_close = gtk::Button::from_icon_name("window-close-symbolic");
    banner_close.add_css_class("flat");
    banner_close.set_tooltip_text(Some("Descartar aviso"));

    let banner = gtk::Box::new(gtk::Orientation::Horizontal, 10);
    banner.add_css_class("error-banner");
    banner.append(&banner_label);
    banner.append(&banner_close);

    let revealer = gtk::Revealer::new();
    revealer.set_transition_type(gtk::RevealerTransitionType::SlideUp);
    revealer.set_reveal_child(false);
    revealer.set_child(Some(&banner));

    let model_dismiss = model.clone();
    banner_close.connect_clicked(move |_| model_dismiss.set_error(None));

    let revealer_c = revealer.clone();
    let banner_label_c = banner_label.clone();
    model.subscribe(move |data| match &data.error {
        Some(message) => {
            banner_label_c.set_text(message);
            revealer_c.set_reveal_child(true);
        }
        None => revealer_c.set_reveal_child(false),
    });

    let header_track_c = header_track.clone();
    let caption_c = caption.clone();
    let dynamic_color_c = dynamic_color.clone();
    model.subscribe(move |data| match data.current() {
        Some(track) => {
            let album = track.album.trim();
            header_track_c.set_text(if album.is_empty() {
                &track.title
            } else {
                album
            });
            caption_c.set_text(if data.playing {
                "REPRODUCIENDO"
            } else {
                "EN PAUSA"
            });
            theme::apply_dynamic_accent(track.cover_path.as_deref(), dynamic_color_c.get());
        }
        None => {
            header_track_c.set_text("—");
            caption_c.set_text("SIN REPRODUCCIÓN");
            theme::apply_dynamic_accent(None, dynamic_color_c.get());
        }
    });

    // -- Composición normal -------------------------------------------------
    let content = gtk::Box::new(gtk::Orientation::Vertical, 14);
    content.set_margin_top(8);
    content.set_margin_bottom(16);
    content.set_margin_start(20);
    content.set_margin_end(20);
    content.append(&main);
    content.append(&revealer);
    content.append(&player_bar.root);

    let toolbar = adw::ToolbarView::new();
    toolbar.add_top_bar(&header);
    toolbar.set_content(Some(&content));

    let view_stack = gtk::Stack::new();
    view_stack.set_transition_type(gtk::StackTransitionType::Crossfade);
    view_stack.set_vexpand(true);
    // Sin tamaño homogéneo, la ventana puede encogerse al modo zen aunque la
    // vista normal tenga un ancho mínimo mayor.
    view_stack.set_hhomogeneous(false);
    view_stack.set_vhomogeneous(false);
    view_stack.add_named(&toolbar, Some("normal"));

    let normal_size = Rc::new(Cell::new(window.default_size()));
    let zen: Rc<RefCell<Option<ZenView>>> = Rc::new(RefCell::new(None));
    let widget: Rc<RefCell<Option<WidgetView>>> = Rc::new(RefCell::new(None));

    // Aplica el marco de la ventana al modo actual: decoración, fondo
    // translúcido del zen de ventana y margen de la tarjeta. Se llama al
    // cambiar de modo o de preferencia, así el cambio se ve al instante.
    let refresh_frame: Rc<dyn Fn()> = {
        let window = window.clone();
        let mode = zen_mode.clone();
        let zen = zen.clone();
        let widget = widget.clone();
        let translucent = translucent.clone();
        Rc::new(move || {
            let mode = mode.get();
            let soft = mode == ZenMode::Window && translucent.get();
            if soft {
                window.add_css_class("glass");
            } else {
                window.remove_css_class("glass");
            }
            window.set_decorated(mode == ZenMode::Off);
            if let Some(view) = zen.borrow().as_ref() {
                view.set_window_frame(mode == ZenMode::Window, translucent.get());
            }
            if let Some(view) = widget.borrow().as_ref() {
                view.set_translucent(translucent.get());
            }
        })
    };

    let exit_zen: Rc<dyn Fn()> = {
        let window = window.clone();
        let stack = view_stack.clone();
        let mode = zen_mode.clone();
        let normal_size = normal_size.clone();
        let refresh_frame = refresh_frame.clone();
        Rc::new(move || {
            stack.set_visible_child_name("normal");
            window.unfullscreen();
            window.set_resizable(true);
            window.set_size_request(NORMAL_MIN_WIDTH, NORMAL_MIN_HEIGHT);
            let (width, height) = normal_size.get();
            window.set_default_size(width, height);
            mode.set(ZenMode::Off);
            refresh_frame();
        })
    };

    let enter_zen: Rc<dyn Fn(i32, bool)> = {
        let stack = view_stack.clone();
        let zen = zen.clone();
        let model = model.clone();
        let engine = engine.clone();
        let rotation_secs = rotation_secs.clone();
        let exit_zen = exit_zen.clone();
        let lyrics_online = lyrics_online.clone();
        let lyrics_offset_ms = config.lyrics_offset_ms;
        Rc::new(move |cover_size, fullscreen| {
            let mut slot = zen.borrow_mut();
            if slot.is_none() {
                let view = ZenView::new(
                    &model,
                    &engine,
                    rotation_secs.clone(),
                    exit_zen.clone(),
                    cover_size,
                    lyrics_online.clone(),
                    lyrics_offset_ms,
                );
                // La ventana zen se arrastra desde cualquier zona libre, no
                // solo desde la barra superior: así se puede mover en modo
                // ventana, que no tiene decoración.
                let handle = gtk::WindowHandle::new();
                handle.set_hexpand(true);
                handle.set_vexpand(true);
                handle.set_child(Some(&view.root));
                stack.add_named(&handle, Some("zen"));
                *slot = Some(view);
            } else if let Some(view) = slot.as_ref() {
                view.set_cover_size(cover_size);
            }
            if let Some(view) = slot.as_ref() {
                view.set_fullscreen(fullscreen);
            }
            stack.set_visible_child_name("zen");
        })
    };

    let activate_zen_window: Rc<dyn Fn()> = {
        let window = window.clone();
        let mode = zen_mode.clone();
        let normal_size = normal_size.clone();
        let enter_zen = enter_zen.clone();
        let refresh_frame = refresh_frame.clone();
        Rc::new(move || {
            if mode.get() == ZenMode::Off {
                let width = window.width();
                let height = window.height();
                if width > 0 && height > 0 {
                    normal_size.set((width, height));
                }
            }
            enter_zen(ZEN_WINDOW_COVER, false);
            window.unfullscreen();
            window.set_resizable(false);
            window.set_size_request(ZEN_WINDOW_WIDTH, ZEN_WINDOW_HEIGHT);
            window.set_default_size(ZEN_WINDOW_WIDTH, ZEN_WINDOW_HEIGHT);
            mode.set(ZenMode::Window);
            refresh_frame();
        })
    };

    let activate_zen_fullscreen: Rc<dyn Fn()> = {
        let window = window.clone();
        let mode = zen_mode.clone();
        let normal_size = normal_size.clone();
        let enter_zen = enter_zen.clone();
        let refresh_frame = refresh_frame.clone();
        Rc::new(move || {
            if mode.get() == ZenMode::Off {
                let width = window.width();
                let height = window.height();
                if width > 0 && height > 0 {
                    normal_size.set((width, height));
                }
            }
            // La portada compacta queda oculta: en pantalla completa manda la
            // página de letras, con su propia miniatura en la barra inferior.
            enter_zen(ZEN_WINDOW_COVER, true);
            window.set_resizable(true);
            window.set_size_request(NORMAL_MIN_WIDTH, NORMAL_MIN_HEIGHT);
            window.fullscreen();
            mode.set(ZenMode::Fullscreen);
            refresh_frame();
        })
    };

    // -- Modo widget -------------------------------------------------------
    let exit_widget: Rc<dyn Fn()> = {
        let window = window.clone();
        let widget = widget.clone();
        Rc::new(move || {
            let slot = widget.borrow();
            let Some(view) = slot.as_ref() else {
                return;
            };
            // El modelo conserva sus suscripciones. Reutilizar la vista evita
            // duplicarlas y separar la ventana oculta permite salir de Lira.
            view.window.set_visible(false);
            view.window.set_application(None::<&gtk::Application>);
            window.set_visible(true);
            window.present();
            log::debug!("modo widget: de vuelta en la ventana principal");
        })
    };

    let enter_widget: Rc<dyn Fn()> = {
        let app = app.clone();
        let window = window.clone();
        let model = model.clone();
        let engine = engine.clone();
        #[cfg(not(windows))]
        let rotation_secs = rotation_secs.clone();
        let exit_widget = exit_widget.clone();
        let exit_zen = exit_zen.clone();
        let widget = widget.clone();
        let translucent = translucent.clone();
        Rc::new(move || {
            // El widget sustituye a la ventana principal; si había un modo zen
            // activo se cierra antes para no dejar dos vistas vivas.
            exit_zen();
            let mut slot = widget.borrow_mut();
            let view = slot.get_or_insert_with(|| {
                WidgetView::new(
                    &app,
                    &model,
                    &engine,
                    #[cfg(not(windows))]
                    rotation_secs.clone(),
                    exit_widget.clone(),
                    translucent.get(),
                )
            });
            view.window.set_application(Some(&app));
            view.window.present();
            window.set_visible(false);
        })
    };

    view_stack.set_visible_child_name("normal");
    window.set_content(Some(&view_stack));

    // -- Acciones de apariencia y modo zen --------------------------------
    let theme_action = gio::SimpleAction::new_stateful(
        "theme",
        Some(glib::VariantTy::STRING),
        &config.theme.as_str().to_variant(),
    );
    {
        let settings = settings.clone();
        theme_action.connect_change_state(move |action, state| {
            let Some(state) = state else {
                return;
            };
            let Some(mode) = state.str().and_then(ThemeMode::from_key) else {
                return;
            };
            theme::apply_color_scheme(mode);
            settings.mutate(|s| s.theme = mode);
            action.set_state(state);
        });
    }
    window.add_action(&theme_action);

    let rotation_action = gio::SimpleAction::new_stateful(
        "rotation",
        Some(glib::VariantTy::UINT32),
        &config.rotation_secs.to_variant(),
    );
    {
        let settings = settings.clone();
        let rotation_secs = rotation_secs.clone();
        rotation_action.connect_change_state(move |action, state| {
            let Some(state) = state else {
                return;
            };
            let Some(seconds) = state.get::<u32>() else {
                return;
            };
            rotation_secs.set(seconds);
            settings.mutate(|s| s.rotation_secs = seconds);
            action.set_state(state);
        });
    }
    window.add_action(&rotation_action);

    let lyrics_online_action =
        gio::SimpleAction::new_stateful("lyrics-online", None, &config.lyrics_online.to_variant());
    {
        let settings = settings.clone();
        let lyrics_online = lyrics_online.clone();
        lyrics_online_action.connect_change_state(move |action, state| {
            let Some(state) = state else {
                return;
            };
            let Some(enabled) = state.get::<bool>() else {
                return;
            };
            lyrics_online.set(enabled);
            settings.mutate(|s| s.lyrics_online = enabled);
            action.set_state(state);
        });
    }
    window.add_action(&lyrics_online_action);

    let dynamic_color_action =
        gio::SimpleAction::new_stateful("dynamic-color", None, &config.dynamic_color.to_variant());
    {
        let settings = settings.clone();
        let dynamic_color = dynamic_color.clone();
        let model = model.clone();
        dynamic_color_action.connect_change_state(move |action, state| {
            let Some(state) = state else {
                return;
            };
            let Some(enabled) = state.get::<bool>() else {
                return;
            };
            dynamic_color.set(enabled);
            settings.mutate(|s| s.dynamic_color = enabled);
            let cover = model.current_track().and_then(|track| track.cover_path);
            theme::apply_dynamic_accent(cover.as_deref(), enabled);
            action.set_state(state);
        });
    }
    window.add_action(&dynamic_color_action);

    let zen_window_action = gio::SimpleAction::new("zen-window", None);
    {
        let mode = zen_mode.clone();
        let exit_zen = exit_zen.clone();
        let activate = activate_zen_window.clone();
        zen_window_action.connect_activate(move |_, _| {
            if mode.get() == ZenMode::Window {
                exit_zen();
            } else {
                activate();
            }
        });
    }
    window.add_action(&zen_window_action);

    let zen_fullscreen_action = gio::SimpleAction::new("zen-fullscreen", None);
    {
        let mode = zen_mode.clone();
        let exit_zen = exit_zen.clone();
        let activate = activate_zen_fullscreen.clone();
        zen_fullscreen_action.connect_activate(move |_, _| {
            if mode.get() == ZenMode::Fullscreen {
                exit_zen();
            } else {
                activate();
            }
        });
    }
    window.add_action(&zen_fullscreen_action);

    let exit_zen_action = gio::SimpleAction::new("exit-zen", None);
    {
        let exit_zen = exit_zen.clone();
        exit_zen_action.connect_activate(move |_, _| exit_zen());
    }
    window.add_action(&exit_zen_action);

    let translucent_action =
        gio::SimpleAction::new_stateful("translucent", None, &config.translucent.to_variant());
    {
        let settings = settings.clone();
        let translucent = translucent.clone();
        let refresh_frame = refresh_frame.clone();
        translucent_action.connect_change_state(move |action, state| {
            let Some(state) = state else {
                return;
            };
            let Some(enabled) = state.get::<bool>() else {
                return;
            };
            translucent.set(enabled);
            settings.mutate(|s| s.translucent = enabled);
            refresh_frame();
            action.set_state(state);
        });
    }
    window.add_action(&translucent_action);

    let widget_action = gio::SimpleAction::new("widget", None);
    {
        let widget = widget.clone();
        let enter_widget = enter_widget.clone();
        let exit_widget = exit_widget.clone();
        widget_action.connect_activate(move |_, _| {
            if widget
                .borrow()
                .as_ref()
                .is_some_and(|view| view.window.is_visible())
            {
                exit_widget();
            } else {
                enter_widget();
            }
        });
    }
    window.add_action(&widget_action);

    // -- Atajos que deben funcionar aunque cambie el foco -----------------
    let keys = gtk::EventControllerKey::new();
    keys.set_propagation_phase(gtk::PropagationPhase::Capture);
    {
        let window = window.clone();
        let model = model.clone();
        let engine = engine.clone();
        let open = on_open.clone();
        let activate_zen_window = activate_zen_window.clone();
        let activate_zen_fullscreen = activate_zen_fullscreen.clone();
        let mode = zen_mode.clone();
        let exit_zen = exit_zen.clone();
        keys.connect_key_pressed(move |_, key, _, state| {
            let editing = GtkWindowExt::focus(&window).is_some_and(|focus| {
                focus.is::<gtk::Entry>()
                    || focus.is::<gtk::TextView>()
                    || focus.is::<gtk::SpinButton>()
            });

            if key == gdk::Key::F10 {
                if model.current_track().is_some() {
                    engine.toggle();
                } else {
                    open();
                }
                return glib::Propagation::Stop;
            }

            if key == gdk::Key::space && !editing {
                if model.current_track().is_some() {
                    engine.toggle();
                } else {
                    open();
                }
                return glib::Propagation::Stop;
            }

            if key == gdk::Key::Escape && mode.get() != ZenMode::Off {
                exit_zen();
                return glib::Propagation::Stop;
            }

            if key == gdk::Key::z && !editing {
                if mode.get() == ZenMode::Window {
                    exit_zen();
                } else {
                    activate_zen_window();
                }
                return glib::Propagation::Stop;
            }

            if key == gdk::Key::F11 {
                if mode.get() == ZenMode::Fullscreen {
                    exit_zen();
                } else {
                    activate_zen_fullscreen();
                }
                return glib::Propagation::Stop;
            }

            // Ctrl+←/→ y las flechas simples se dejan a los aceleradores.
            let _ = state;
            glib::Propagation::Proceed
        });
    }
    window.add_controller(keys);

    // -- Persistencia de geometría ----------------------------------------
    let settings_close = settings.clone();
    let normal_size_close = normal_size.clone();
    let mode_close = zen_mode.clone();
    window.connect_close_request(move |window| {
        let (width, height) = if mode_close.get() == ZenMode::Off {
            (window.width(), window.height())
        } else {
            normal_size_close.get()
        };
        if width > 0 && height > 0 {
            settings_close.mutate(|s| {
                s.window_width = width;
                s.window_height = height;
            });
            if let Err(err) = settings_close.save_now() {
                log::warn!("no se pudo guardar la configuración al cerrar: {err}");
            }
        }
        glib::Propagation::Proceed
    });

    // Hook de desarrollo para capturas del modo zen sin simulate teclas.
    if let Ok(mode) = std::env::var("LIRA_ZEN") {
        match mode.as_str() {
            "window" => activate_zen_window(),
            "fullscreen" => activate_zen_fullscreen(),
            _ => {}
        }
    }

    // Hook de desarrollo para abrir el modo widget directamente.
    if std::env::var_os("LIRA_WIDGET").is_some() {
        enter_widget();
    }

    // -- Captura de depuración --------------------------------------------
    // `LIRA_SNAPSHOT=/ruta.png` guarda una imagen de la ventana tras el primer
    // frame. Sirve para documentar y revisar la interfaz sin herramientas
    // externas de captura.
    if let Some(path) = std::env::var_os("LIRA_SNAPSHOT") {
        // Espera ~1.5 s desde que la ventana está lista para que la
        // reproducción publique duración y posición. `LIRA_SNAPSHOT_DELAY_MS`
        // permite esperar más en pruebas de red o escaneos.
        let initial_delay = std::env::var("LIRA_SNAPSHOT_DELAY_MS")
            .ok()
            .and_then(|value| value.parse::<u64>().ok())
            .unwrap_or(0);
        // En modo widget la captura debe ser de la ventana pequeña.
        let target: gtk::Widget = match widget.borrow().as_ref() {
            Some(view) => view.window.clone().upcast(),
            None => window.clone().upcast(),
        };
        schedule_capture(target, std::path::PathBuf::from(path), 30, 5, initial_delay);
    }

    MainWindow {
        window,
        zen_mode,
        widget_started: widget.borrow().is_some(),
    }
}

/// Reintenta hasta que la ventana esté asignada, tenga renderer y el
/// instantáneo produzca un nodo válido.
fn schedule_capture(
    window: gtk::Widget,
    path: std::path::PathBuf,
    attempts: u8,
    delay_ticks: u8,
    initial_delay_ms: u64,
) {
    let wait = 300 + initial_delay_ms;
    glib::timeout_add_local_once(std::time::Duration::from_millis(wait), move || {
        let ready = window.width() > 0
            && window.height() > 0
            && window.is_mapped()
            && window
                .native()
                .is_some_and(|native| native.renderer().is_some());
        if ready && delay_ticks == 0 && capture_window(&window, &path) {
            return;
        }
        if attempts > 0 {
            schedule_capture(window, path, attempts - 1, delay_ticks.saturating_sub(1), 0);
        } else {
            log::warn!(
                "captura: no se pudo guardar la imagen ({}x{}, mapped={})",
                window.width(),
                window.height(),
                window.is_mapped()
            );
        }
    });
}

/// Devuelve `true` solo si el PNG se escribió correctamente.
fn capture_window(window: &gtk::Widget, path: &std::path::Path) -> bool {
    let width = window.width();
    let height = window.height();
    if width <= 0 || height <= 0 {
        log::debug!("captura: la ventana aún no tiene tamaño");
        return false;
    }
    let paintable = gtk::WidgetPaintable::new(Some(window));
    let snapshot = gtk::Snapshot::new();
    paintable.snapshot(&snapshot, f64::from(width), f64::from(height));
    let Some(node) = snapshot.to_node() else {
        log::debug!("captura: el nodo de render está vacío");
        return false;
    };
    let Some(renderer) = window.native().and_then(|native| native.renderer()) else {
        log::debug!("captura: la ventana no tiene renderer");
        return false;
    };
    let texture = renderer.render_texture(&node, None);
    match texture.save_to_png(path) {
        Ok(()) => {
            log::info!("captura guardada en {}", path.display());
            true
        }
        Err(err) => {
            log::warn!("no se pudo guardar la captura: {err}");
            false
        }
    }
}
