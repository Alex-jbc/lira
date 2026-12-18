use std::cell::RefCell;
use std::collections::HashSet;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use gtk::prelude::*;

use crate::app::state::PlayerModel;
use crate::audio::AudioEngine;
use crate::library::Track;
use crate::library::db::LibraryDb;
use crate::library::scanner;
#[cfg(target_os = "linux")]
use crate::mpris;
use crate::settings::SettingsStore;
use crate::ui::theme;
use crate::ui::window;
use crate::utils::paths;
use crate::{APP_ID, APP_NAME};

struct Services {
    model: PlayerModel,
    engine: AudioEngine,
    #[cfg(target_os = "linux")]
    _mpris: Option<mpris::Mpris>,
}

/// Evita dos escaneos simultáneos sobre la misma base de datos.
static SCANNING: AtomicBool = AtomicBool::new(false);

/// Cada cuánto se comprueba si aparecieron archivos nuevos en las carpetas de
/// la biblioteca. El escaneo es incremental (solo relee lo que cambió), así
/// que una pasada periódica sale muy barata y evita tener que reabrir la
/// carpeta o pulsar F5 tras descargar una canción.
const WATCH_INTERVAL: Duration = Duration::from_secs(30);

/// Por qué se lanza un escaneo. La vigilancia periódica añade las pistas
/// nuevas a la cola; los escaneos pedidos por el usuario solo actualizan la
/// biblioteca para no alterar la reproducción en curso.
#[derive(Clone, Copy, PartialEq, Eq)]
enum ScanReason {
    Manual,
    Watch,
}

thread_local! {
    /// Servicios vivos mientras la aplicación esté abierta (hilo principal).
    static SERVICES: RefCell<Option<Rc<Services>>> = const { RefCell::new(None) };
}

pub fn run() -> glib::ExitCode {
    glib::set_application_name(APP_NAME);
    glib::set_prgname(Some("lira"));

    let app = adw::Application::builder()
        .application_id(APP_ID)
        .flags(gio::ApplicationFlags::HANDLES_OPEN)
        .build();
    app.connect_startup(|_| theme::install_css());
    app.connect_activate(|app| {
        ensure_services(app);
    });
    app.connect_open(|app, files, _hint| {
        let services = ensure_services(app);
        open_files(&services, files);
    });
    app.run()
}

/// Construye la ventana y los servicios una sola vez; en activaciones
/// posteriores solo presenta la ventana existente.
fn ensure_services(app: &adw::Application) -> Rc<Services> {
    if let Some(existing) = SERVICES.with(|cell| cell.borrow().clone()) {
        if let Some(window) = app.active_window() {
            window.present();
        }
        return existing;
    }

    let settings = SettingsStore::load();
    theme::apply_color_scheme(settings.get().theme);

    let model = PlayerModel::from_settings(&settings.get());
    let engine = AudioEngine::new(model.clone());

    persist_preferences(&model, &settings);

    let main = window::build(app, model.clone(), engine.clone(), settings.clone());
    register_actions(app, &main.window, &model, &engine, &settings);
    #[cfg(target_os = "linux")]
    setup_notifications(app, &main.window, &model);

    let services = Rc::new(Services {
        model: model.clone(),
        #[cfg(target_os = "linux")]
        _mpris: mpris::start(&model, &engine, &main.window),
        engine,
    });
    SERVICES.with(|cell| *cell.borrow_mut() = Some(services.clone()));
    if !main.widget_started {
        main.window.present();
    }
    load_library_async(&model, &services.engine, &settings);
    start_watcher(&model, &settings);
    services
}

/// Carga los archivos que llegan por línea de comandos o «Abrir con».
fn open_files(services: &Services, files: &[gio::File]) {
    let mut paths: Vec<PathBuf> = Vec::new();
    for file in files {
        let Some(path) = file.path() else {
            continue;
        };
        if path.is_dir() {
            paths.extend(scanner::audio_files(&path));
        } else if path.is_file() {
            paths.push(path);
        }
    }
    paths.sort();
    paths.dedup();
    if paths.is_empty() {
        return;
    }
    // Si el archivo ya está indexado, usa sus metadatos y su carátula.
    let library = services.model.library();
    let tracks: Vec<Track> = paths
        .iter()
        .map(|path| track_for_path(&library, path))
        .collect();
    services.model.set_queue(tracks, 0);
    if let Some(track) = services.model.current_track()
        && let Err(err) = services.engine.play_track(&track)
    {
        services.model.set_error(Some(err.to_string()));
    }
}

/// Reutiliza los metadatos de la biblioteca; si el archivo viene de fuera,
/// los lee antes de encolarlo. Sin esto la cola mostraba solo el nombre del
/// archivo y la búsqueda de letras se quedaba sin artista ni álbum.
fn track_for_path(library: &[Track], path: &std::path::Path) -> Track {
    if let Some(track) = library.iter().find(|track| track.path == path) {
        return track.clone();
    }
    scanner::track_from_file(path).unwrap_or_else(|err| {
        log::warn!(
            "no se pudieron leer los metadatos de {}: {err}",
            path.display()
        );
        Track::from_path(path)
    })
}

/// Guarda volumen, silencio, aleatorio y repetición cuando cambian.
fn persist_preferences(model: &PlayerModel, settings: &SettingsStore) {
    let settings = settings.clone();
    model.subscribe(move |data| {
        let current = settings.get();
        let queue_paths: Vec<PathBuf> = data
            .queue
            .tracks()
            .iter()
            .map(|track| track.path.clone())
            .collect();
        let queue_index = data.queue.current_index();
        if (current.volume - data.volume).abs() > f64::EPSILON
            || current.muted != data.muted
            || current.shuffle != data.queue.shuffle()
            || current.repeat != data.queue.repeat()
            || current.queue_paths != queue_paths
            || current.queue_index != queue_index
        {
            settings.mutate(|s| {
                s.volume = data.volume;
                s.muted = data.muted;
                s.shuffle = data.queue.shuffle();
                s.repeat = data.queue.repeat();
                s.queue_paths = queue_paths;
                s.queue_index = queue_index;
            });
        }
    });
}

fn register_actions(
    app: &adw::Application,
    window: &adw::ApplicationWindow,
    model: &PlayerModel,
    engine: &AudioEngine,
    settings: &SettingsStore,
) {
    let open = gio::SimpleAction::new("open-files", None);
    {
        let window = window.clone();
        let model = model.clone();
        let engine = engine.clone();
        open.connect_activate(move |_, _| open_files_dialog(&window, &model, &engine));
    }
    app.add_action(&open);

    let add_folder = gio::SimpleAction::new("add-folder", None);
    {
        let window = window.clone();
        let model = model.clone();
        let settings = settings.clone();
        add_folder.connect_activate(move |_, _| {
            add_folder_dialog(&window, &model, &settings);
        });
    }
    app.add_action(&add_folder);

    let open_folder = gio::SimpleAction::new("open-folder", None);
    {
        let window = window.clone();
        let model = model.clone();
        let engine = engine.clone();
        let settings = settings.clone();
        open_folder.connect_activate(move |_, _| {
            open_folder_dialog(&window, &model, &engine, &settings);
        });
    }
    app.add_action(&open_folder);

    let refresh_library = gio::SimpleAction::new("refresh-library", None);
    {
        let model = model.clone();
        let settings = settings.clone();
        refresh_library
            .connect_activate(move |_, _| start_scan(&model, &settings, ScanReason::Manual));
    }
    app.add_action(&refresh_library);

    let quit = gio::SimpleAction::new("quit", None);
    {
        let app = app.clone();
        quit.connect_activate(move |_, _| app.quit());
    }
    app.add_action(&quit);

    let play_pause = gio::SimpleAction::new("play-pause", None);
    {
        let model = model.clone();
        let engine = engine.clone();
        play_pause.connect_activate(move |_, _| {
            if model.current_track().is_some() {
                engine.toggle();
            }
        });
    }
    window.add_action(&play_pause);

    let next = gio::SimpleAction::new("next", None);
    {
        let engine = engine.clone();
        next.connect_activate(move |_, _| engine.next());
    }
    window.add_action(&next);

    let previous = gio::SimpleAction::new("previous", None);
    {
        let engine = engine.clone();
        previous.connect_activate(move |_, _| engine.previous());
    }
    window.add_action(&previous);

    let seek_forward = gio::SimpleAction::new("seek-forward", None);
    {
        let model = model.clone();
        let engine = engine.clone();
        seek_forward.connect_activate(move |_, _| engine.seek(model.position() + 5.0));
    }
    window.add_action(&seek_forward);

    let seek_backward = gio::SimpleAction::new("seek-backward", None);
    {
        let model = model.clone();
        let engine = engine.clone();
        seek_backward.connect_activate(move |_, _| engine.seek((model.position() - 5.0).max(0.0)));
    }
    window.add_action(&seek_backward);

    let volume_up = gio::SimpleAction::new("volume-up", None);
    {
        let model = model.clone();
        let engine = engine.clone();
        volume_up.connect_activate(move |_, _| engine.set_volume(model.volume() + 0.05));
    }
    window.add_action(&volume_up);

    let volume_down = gio::SimpleAction::new("volume-down", None);
    {
        let model = model.clone();
        let engine = engine.clone();
        volume_down.connect_activate(move |_, _| engine.set_volume(model.volume() - 0.05));
    }
    window.add_action(&volume_down);

    let toggle_shuffle = gio::SimpleAction::new("toggle-shuffle", None);
    {
        let model = model.clone();
        toggle_shuffle.connect_activate(move |_, _| {
            model.toggle_shuffle();
        });
    }
    window.add_action(&toggle_shuffle);

    let cycle_repeat = gio::SimpleAction::new("cycle-repeat", None);
    {
        let model = model.clone();
        cycle_repeat.connect_activate(move |_, _| {
            model.cycle_repeat();
        });
    }
    window.add_action(&cycle_repeat);

    let toggle_favorite = gio::SimpleAction::new("toggle-favorite", None);
    {
        let model = model.clone();
        toggle_favorite.connect_activate(move |_, _| {
            let Some((path, favorite)) = model.toggle_favorite() else {
                return;
            };
            let db_path = paths::library_db();
            std::thread::spawn(move || {
                if let Err(err) =
                    LibraryDb::open(&db_path).and_then(|db| db.set_favorite(&path, favorite))
                {
                    log::warn!("no se pudo guardar el favorito: {err}");
                }
            });
        });
    }
    window.add_action(&toggle_favorite);

    app.set_accels_for_action("app.open-files", &["<Control>o"]);
    app.set_accels_for_action("app.add-folder", &["<Control><Shift>o"]);
    app.set_accels_for_action("app.refresh-library", &["F5"]);
    app.set_accels_for_action("app.quit", &["<Control>q"]);
    app.set_accels_for_action("win.play-pause", &["space", "F10"]);
    app.set_accels_for_action("win.next", &["<Control>Right"]);
    app.set_accels_for_action("win.previous", &["<Control>Left"]);
    app.set_accels_for_action("win.seek-forward", &["Right"]);
    app.set_accels_for_action("win.seek-backward", &["Left"]);
    app.set_accels_for_action("win.volume-up", &["Up"]);
    app.set_accels_for_action("win.volume-down", &["Down"]);
    app.set_accels_for_action("win.toggle-shuffle", &["<Control>s"]);
    app.set_accels_for_action("win.cycle-repeat", &["<Control>r"]);
}

/// Selector nativo de archivos de audio. Los archivos se ordenan por ruta y
/// sustituyen la cola actual; la primera pista empieza a sonar.
pub fn open_files_dialog(
    window: &adw::ApplicationWindow,
    model: &PlayerModel,
    engine: &AudioEngine,
) {
    let dialog = gtk::FileDialog::builder()
        .title("Abrir archivos de audio")
        .modal(true)
        .build();

    let filter = gtk::FileFilter::new();
    filter.set_name(Some("Audio compatible"));
    // El selector nativo de Windows necesita los sufijos de archivo.
    #[cfg(not(windows))]
    for mime in [
        "audio/mpeg",
        "audio/flac",
        "audio/x-flac",
        "audio/wav",
        "audio/x-wav",
        "audio/ogg",
        "audio/opus",
        "audio/mp4",
        "audio/x-m4a",
        "video/mp4",
    ] {
        filter.add_mime_type(mime);
    }
    for &suffix in scanner::AUDIO_EXTENSIONS {
        filter.add_suffix(suffix);
    }

    let filters = gio::ListStore::new::<gtk::FileFilter>();
    filters.append(&filter);
    dialog.set_filters(Some(&filters));
    dialog.set_default_filter(Some(&filter));

    let window = window.clone();
    let model = model.clone();
    let engine = engine.clone();

    glib::spawn_future_local(async move {
        match dialog.open_multiple_future(Some(&window)).await {
            Ok(files) => {
                let mut paths = Vec::new();
                for index in 0..files.n_items() {
                    if let Some(file) = files.item(index).and_downcast::<gio::File>()
                        && let Some(path) = file.path()
                    {
                        paths.push(path);
                    }
                }
                paths.sort();
                if paths.is_empty() {
                    return;
                }
                let library = model.library();
                let tracks: Vec<Track> = paths
                    .iter()
                    .map(|path| track_for_path(&library, path))
                    .collect();
                model.set_queue(tracks, 0);
                if let Some(track) = model.current_track()
                    && let Err(err) = engine.play_track(&track)
                {
                    model.set_error(Some(err.to_string()));
                }
            }
            Err(err) if err.matches(gtk::DialogError::Dismissed) => {}
            Err(err) => log::warn!("selector de archivos: {err}"),
        }
    });
}

/// Selector de carpeta completa: carga todas las pistas compatibles en la
/// cola, reproduce la primera y la añade a la biblioteca para conservar los
/// metadatos y encontrar novedades en el siguiente arranque.
fn open_folder_dialog(
    window: &adw::ApplicationWindow,
    model: &PlayerModel,
    engine: &AudioEngine,
    settings: &SettingsStore,
) {
    let dialog = gtk::FileDialog::builder()
        .title("Abrir carpeta de música")
        .modal(true)
        .build();

    let window = window.clone();
    let model = model.clone();
    let engine = engine.clone();
    let settings = settings.clone();

    glib::spawn_future_local(async move {
        match dialog.select_folder_future(Some(&window)).await {
            Ok(folder) => {
                let Some(path) = folder.path() else {
                    return;
                };
                open_folder_async(&model, &engine, &settings, path);
            }
            Err(err) if err.matches(gtk::DialogError::Dismissed) => {}
            Err(err) => log::warn!("selector de carpetas: {err}"),
        }
    });
}

fn open_folder_async(
    model: &PlayerModel,
    engine: &AudioEngine,
    settings: &SettingsStore,
    folder: PathBuf,
) {
    let slot = Arc::new(Mutex::new(None));
    let writer = slot.clone();
    let scan_folder = folder.clone();
    std::thread::spawn(move || {
        let files = scanner::audio_files(&scan_folder);
        let tracks: Vec<Track> = files
            .iter()
            .filter_map(|path| match scanner::track_from_file(path) {
                Ok(track) => Some(track),
                Err(err) => {
                    log::warn!("se omite {}: {err}", path.display());
                    None
                }
            })
            .collect();
        *writer.lock().unwrap() = Some(tracks);
    });

    let model = model.clone();
    let engine = engine.clone();
    let settings = settings.clone();
    glib::timeout_add_local(Duration::from_millis(120), move || {
        let done = slot.lock().unwrap().take();
        match done {
            Some(tracks) if !tracks.is_empty() => {
                if !settings.get().library_folders.contains(&folder) {
                    settings.mutate(|s| s.library_folders.push(folder.clone()));
                    if let Err(err) = settings.save_now() {
                        model.set_error(Some(format!(
                            "No se pudo guardar la carpeta en la configuración: {err}"
                        )));
                    }
                }
                log::info!("abriendo carpeta: {} pistas", tracks.len());
                model.set_queue(tracks, 0);
                if let Some(track) = model.current_track()
                    && let Err(err) = engine.play_track(&track)
                {
                    model.set_error(Some(err.to_string()));
                }
                // Indexa en segundo plano para que la carpeta quede en la
                // biblioteca y sus metadatos sobrevivan al reinicio.
                start_scan(&model, &settings, ScanReason::Manual);
                glib::ControlFlow::Break
            }
            Some(_) => {
                model.set_error(Some(
                    "La carpeta no contiene archivos de audio compatibles.".into(),
                ));
                glib::ControlFlow::Break
            }
            None => glib::ControlFlow::Continue,
        }
    });
}

/// Notifica los cambios de pista solo cuando la ventana no está activa.
/// Evita molestar mientras el usuario ya está viendo el reproductor.
#[cfg(target_os = "linux")]
fn setup_notifications(
    app: &adw::Application,
    window: &adw::ApplicationWindow,
    model: &PlayerModel,
) {
    let app = app.clone();
    let window = window.downgrade();
    let last = RefCell::new(None::<PathBuf>);
    model.subscribe(move |data| {
        let Some(track) = data.current() else {
            app.withdraw_notification("now-playing");
            *last.borrow_mut() = None;
            return;
        };
        if last.borrow().as_ref() == Some(&track.path) {
            return;
        }
        *last.borrow_mut() = Some(track.path.clone());

        if window.upgrade().is_some_and(|window| window.is_active()) {
            return;
        }
        let notification = gio::Notification::new(&track.title);
        notification.set_body(Some(&track.subtitle()));
        if let Some(cover) = &track.cover_path {
            notification.set_icon(&gio::FileIcon::new(&gio::File::for_path(cover)));
        }
        app.send_notification(Some("now-playing"), &notification);
    });
}

/// Carga la biblioteca ya indexada sin bloquear el hilo de la interfaz.
fn load_library_async(model: &PlayerModel, engine: &AudioEngine, settings: &SettingsStore) {
    let slot = Arc::new(Mutex::new(None));
    let writer = slot.clone();
    std::thread::spawn(move || {
        let outcome = LibraryDb::open(&paths::library_db())
            .and_then(|db| db.load())
            .map(|rows| rows.into_iter().map(|(track, _)| track).collect::<Vec<_>>())
            .map_err(|err| err.to_string());
        *writer.lock().unwrap() = Some(outcome);
    });

    let model = model.clone();
    let engine = engine.clone();
    let settings = settings.clone();
    glib::timeout_add_local(Duration::from_millis(120), move || {
        let done = slot.lock().unwrap().take();
        match done {
            Some(Ok(tracks)) => {
                log::info!("biblioteca en caché: {} pistas", tracks.len());
                let autoplay =
                    std::env::var_os("LIRA_AUTOPLAY_FIRST").is_some() && !tracks.is_empty();
                model.set_library(tracks);
                let library = model.library();
                model.refresh_queue_metadata(&library);
                if autoplay {
                    let library = model.library();
                    let start = library
                        .iter()
                        .position(|track| track.cover_path.is_some())
                        .unwrap_or(0);
                    model.set_queue(library, start);
                    engine.play_index(start);
                }
                // Los archivos nuevos se detectan sin exigir F5: el escaneo
                // es incremental y reutiliza las pistas ya indexadas.
                if !settings.get().library_folders.is_empty() {
                    start_scan(&model, &settings, ScanReason::Manual);
                }
                glib::ControlFlow::Break
            }
            Some(Err(err)) => {
                log::warn!("no se pudo abrir la biblioteca: {err}");
                model.set_error(Some(format!("No se pudo abrir la biblioteca: {err}")));
                glib::ControlFlow::Break
            }
            None => glib::ControlFlow::Continue,
        }
    });
}

/// Escanea las carpetas configuradas en un hilo aparte y actualiza la
/// biblioteca cuando termina.
fn start_scan(model: &PlayerModel, settings: &SettingsStore, reason: ScanReason) {
    let folders = settings.get().library_folders;
    if folders.is_empty() {
        if reason == ScanReason::Manual {
            model.set_error(Some(
                "Añade una carpeta desde el menú para crear la biblioteca.".into(),
            ));
        }
        return;
    }
    if SCANNING.swap(true, Ordering::SeqCst) {
        log::info!("ya hay un escaneo en curso");
        return;
    }

    // Rutas conocidas antes de este escaneo: distinguen las pistas realmente
    // nuevas de las que solo se han reindexado.
    let previous: HashSet<PathBuf> = model
        .library()
        .into_iter()
        .map(|track| track.path)
        .collect();

    let slot = Arc::new(Mutex::new(None));
    let writer = slot.clone();
    let db_path = paths::library_db();
    std::thread::spawn(move || {
        let outcome = scanner::scan(&db_path, &folders).map_err(|err| err.to_string());
        *writer.lock().unwrap() = Some(outcome);
    });

    let model = model.clone();
    glib::timeout_add_local(Duration::from_millis(200), move || {
        let done = slot.lock().unwrap().take();
        match done {
            Some(Ok(summary)) => {
                SCANNING.store(false, Ordering::SeqCst);
                log::info!(
                    "biblioteca: {} pistas (+{}, {} actualizadas, {} eliminadas, {} omitidas)",
                    summary.tracks.len(),
                    summary.added,
                    summary.updated,
                    summary.removed,
                    summary.skipped
                );
                let fresh: Vec<Track> = summary
                    .tracks
                    .iter()
                    .filter(|track| !previous.contains(&track.path))
                    .cloned()
                    .collect();
                model.set_library(summary.tracks);
                let library = model.library();
                model.refresh_queue_metadata(&library);
                if reason == ScanReason::Watch {
                    if !fresh.is_empty() {
                        log::info!("{} pistas nuevas: se añaden a la cola", fresh.len());
                        model.append_to_queue(fresh);
                    }
                } else if model.snapshot().queue.is_empty() && !library.is_empty() {
                    // En el primer arranque o al añadir la primera carpeta, una
                    // cola vacía no debe dejar la biblioteca sin forma de sonar.
                    model.set_queue(library, 0);
                }
                glib::ControlFlow::Break
            }
            Some(Err(err)) => {
                SCANNING.store(false, Ordering::SeqCst);
                model.set_error(Some(format!("No se pudo escanear la biblioteca: {err}")));
                glib::ControlFlow::Break
            }
            None => glib::ControlFlow::Continue,
        }
    });
}

/// Vigila las carpetas de la biblioteca para que una canción descargada
/// aparezca sola, sin tener que reabrir la carpeta ni pulsar F5.
fn start_watcher(model: &PlayerModel, settings: &SettingsStore) {
    let model = model.clone();
    let settings = settings.clone();
    glib::timeout_add_local(WATCH_INTERVAL, move || {
        if !settings.get().library_folders.is_empty() {
            start_scan(&model, &settings, ScanReason::Watch);
        }
        glib::ControlFlow::Continue
    });
}

fn add_folder_dialog(
    window: &adw::ApplicationWindow,
    model: &PlayerModel,
    settings: &SettingsStore,
) {
    let dialog = gtk::FileDialog::builder()
        .title("Añadir carpeta a la biblioteca")
        .modal(true)
        .build();

    let window = window.clone();
    let model = model.clone();
    let settings = settings.clone();

    glib::spawn_future_local(async move {
        match dialog.select_folder_future(Some(&window)).await {
            Ok(folder) => {
                let Some(path) = folder.path() else {
                    return;
                };
                if !settings.get().library_folders.contains(&path) {
                    settings.mutate(|s| s.library_folders.push(path));
                    if let Err(err) = settings.save_now() {
                        model.set_error(Some(format!(
                            "No se pudo guardar la carpeta en la configuración: {err}"
                        )));
                        return;
                    }
                }
                start_scan(&model, &settings, ScanReason::Manual);
            }
            Err(err) if err.matches(gtk::DialogError::Dismissed) => {}
            Err(err) => log::warn!("selector de carpetas: {err}"),
        }
    });
}
