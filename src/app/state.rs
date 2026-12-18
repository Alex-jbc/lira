//! Estado observable de reproducción.
//!
//! Es la única fuente de verdad para la interfaz y (más adelante) para MPRIS.
//! Los componentes se suscriben y leen el estado; las mutaciones pasan por los
//! métodos de [`PlayerModel`].

use std::cell::RefCell;
use std::rc::Rc;

use crate::library::model::Track;
use crate::playlist::queue::{AdvanceReason, PlayQueue, RepeatMode};
use crate::settings::Settings;
use crate::utils::time::format_clock;

#[derive(Debug)]
pub struct PlayerData {
    pub queue: PlayQueue,
    pub playing: bool,
    pub position: f64,
    pub duration: Option<f64>,
    pub volume: f64,
    pub muted: bool,
    /// Último error de reproducción legible para el usuario.
    pub error: Option<String>,
    /// Pistas indexadas de la biblioteca (no implica que estén en la cola).
    pub library: Vec<Track>,
}

impl PlayerData {
    pub fn current(&self) -> Option<&Track> {
        self.queue.current()
    }

    pub fn elapsed_label(&self) -> String {
        format_clock(self.position)
    }

    pub fn duration_label(&self) -> String {
        self.duration
            .map(format_clock)
            .unwrap_or_else(|| "--:--".into())
    }

    /// Fracción 0..1 para la barra de progreso.
    pub fn progress(&self) -> f64 {
        match self.duration {
            Some(total) if total > 0.0 => (self.position / total).clamp(0.0, 1.0),
            _ => 0.0,
        }
    }
}

type Listener = Box<dyn Fn(&PlayerData)>;
type PositionListener = Box<dyn Fn(f64, Option<f64>)>;

struct Inner {
    data: RefCell<PlayerData>,
    listeners: RefCell<Vec<Listener>>,
    position_listeners: RefCell<Vec<PositionListener>>,
}

#[derive(Clone)]
pub struct PlayerModel {
    inner: Rc<Inner>,
}

impl PlayerModel {
    pub fn from_settings(settings: &Settings) -> Self {
        let mut queue = PlayQueue::new();
        queue.set_shuffle(settings.shuffle);
        queue.set_repeat(settings.repeat);
        if !settings.queue_paths.is_empty() {
            let tracks: Vec<Track> = settings
                .queue_paths
                .iter()
                .map(|path| Track::from_path(path))
                .collect();
            let start = settings
                .queue_index
                .unwrap_or(0)
                .min(tracks.len().saturating_sub(1));
            queue.set_tracks(tracks, start);
        }
        Self {
            inner: Rc::new(Inner {
                data: RefCell::new(PlayerData {
                    queue,
                    playing: false,
                    position: 0.0,
                    duration: None,
                    volume: settings.volume,
                    muted: settings.muted,
                    error: None,
                    library: Vec::new(),
                }),
                listeners: RefCell::new(Vec::new()),
                position_listeners: RefCell::new(Vec::new()),
            }),
        }
    }

    pub fn subscribe<F>(&self, listener: F)
    where
        F: Fn(&PlayerData) + 'static,
    {
        self.inner.listeners.borrow_mut().push(Box::new(listener));
    }

    pub fn subscribe_position<F>(&self, listener: F)
    where
        F: Fn(f64, Option<f64>) + 'static,
    {
        self.inner
            .position_listeners
            .borrow_mut()
            .push(Box::new(listener));
    }

    /// Aplica una mutación y notifica a los suscriptores.
    ///
    /// Regla: un listener no debe mutar el modelo (provocaría un préstamo
    /// reentrante de `RefCell`).
    pub fn update<F>(&self, f: F)
    where
        F: FnOnce(&mut PlayerData),
    {
        {
            let mut data = self.inner.data.borrow_mut();
            f(&mut data);
        }
        self.notify();
    }

    pub fn notify(&self) {
        let data = self.inner.data.borrow();
        for listener in self.inner.listeners.borrow().iter() {
            listener(&data);
        }
    }

    /// Actualiza solo posición y duración (5 Hz), sin repintar toda la UI.
    pub fn update_position(&self, position: f64) {
        let duration = {
            let mut data = self.inner.data.borrow_mut();
            data.position = position.max(0.0);
            data.duration
        };
        for listener in self.inner.position_listeners.borrow().iter() {
            listener(position, duration);
        }
    }

    pub fn set_duration(&self, duration: Option<f64>) {
        let changed = {
            let mut data = self.inner.data.borrow_mut();
            let changed = data.duration != duration;
            data.duration = duration;
            if let Some(seconds) = duration
                && let Some(track) = data.queue.current_mut()
            {
                track.duration = Some(std::time::Duration::from_secs_f64(seconds));
            }
            changed
        };
        if changed {
            self.notify();
        }
    }

    pub fn set_playing(&self, playing: bool) {
        self.update(|d| d.playing = playing);
    }

    pub fn set_error(&self, error: Option<String>) {
        self.update(|d| d.error = error);
    }

    /// Sustituye la biblioteca indexada. No altera la cola actual.
    pub fn set_library(&self, tracks: Vec<Track>) {
        self.update(|d| d.library = tracks);
    }

    /// Completa los metadatos de las pistas restauradas desde la configuración
    /// cuando termina de cargarse la biblioteca.
    pub fn refresh_queue_metadata(&self, library: &[Track]) {
        let changed = {
            let mut data = self.inner.data.borrow_mut();
            let mut changed = false;
            for track in data.queue.tracks_mut() {
                if let Some(found) = library
                    .iter()
                    .find(|candidate| candidate.path == track.path)
                    && track != found
                {
                    *track = found.clone();
                    changed = true;
                }
            }
            changed
        };
        if changed {
            self.notify();
        }
    }

    pub fn library(&self) -> Vec<Track> {
        self.inner.data.borrow().library.clone()
    }

    pub fn current_track(&self) -> Option<Track> {
        self.inner.data.borrow().queue.current().cloned()
    }

    pub fn is_playing(&self) -> bool {
        self.inner.data.borrow().playing
    }

    pub fn duration(&self) -> Option<f64> {
        self.inner.data.borrow().duration
    }

    pub fn volume(&self) -> f64 {
        self.inner.data.borrow().volume
    }

    pub fn position(&self) -> f64 {
        self.inner.data.borrow().position
    }

    pub fn set_queue(&self, tracks: Vec<Track>, start: usize) {
        self.update(|d| {
            d.queue.set_tracks(tracks, start);
            d.position = 0.0;
            d.duration = d
                .queue
                .current()
                .and_then(|t| t.duration)
                .map(|d| d.as_secs_f64());
            d.error = None;
        });
    }

    /// Añade pistas al final de la cola sin tocar la que está sonando.
    ///
    /// Se usa al detectar archivos nuevos en las carpetas de la biblioteca.
    /// Si la cola está vacía no se rellena: basta con que la pista aparezca en
    /// la biblioteca, y el usuario decide cuándo encolarla.
    pub fn append_to_queue(&self, tracks: Vec<Track>) {
        if tracks.is_empty() {
            return;
        }
        self.update(|d| {
            if d.queue.is_empty() {
                return;
            }
            let known: std::collections::HashSet<std::path::PathBuf> = d
                .queue
                .tracks()
                .iter()
                .map(|track| track.path.clone())
                .collect();
            let fresh: Vec<Track> = tracks
                .into_iter()
                .filter(|track| !known.contains(&track.path))
                .collect();
            if !fresh.is_empty() {
                d.queue.extend(fresh);
            }
        });
    }

    pub fn advance(&self, reason: AdvanceReason) -> Option<Track> {
        let mut next = None;
        self.update(|d| {
            if let Some((_, track)) = d.queue.next(reason) {
                d.position = 0.0;
                d.duration = track.duration.map(|x| x.as_secs_f64());
                d.error = None;
                next = Some(track);
            }
        });
        next
    }

    pub fn previous(&self) -> Option<Track> {
        let mut prev = None;
        self.update(|d| {
            if let Some((_, track)) = d.queue.previous() {
                d.position = 0.0;
                d.duration = track.duration.map(|x| x.as_secs_f64());
                d.error = None;
                prev = Some(track);
            }
        });
        prev
    }

    pub fn jump_to(&self, index: usize) -> Option<Track> {
        let mut track = None;
        self.update(|d| {
            d.queue.set_current(index);
            d.position = 0.0;
            d.duration = d
                .queue
                .current()
                .and_then(|t| t.duration)
                .map(|d| d.as_secs_f64());
            d.error = None;
            track = d.queue.current().cloned();
        });
        track
    }

    pub fn set_volume(&self, volume: f64) {
        self.update(|d| {
            d.volume = volume.clamp(0.0, 1.0);
            if d.volume > 0.0 {
                d.muted = false;
            }
        });
    }

    pub fn toggle_mute(&self) {
        self.update(|d| d.muted = !d.muted);
    }

    pub fn set_muted(&self, muted: bool) {
        self.update(|d| d.muted = muted);
    }

    pub fn toggle_shuffle(&self) -> bool {
        let mut enabled = false;
        self.update(|d| enabled = d.queue.toggle_shuffle());
        enabled
    }

    pub fn set_shuffle(&self, enabled: bool) {
        self.update(|d| d.queue.set_shuffle(enabled));
    }

    pub fn cycle_repeat(&self) -> RepeatMode {
        let mut mode = RepeatMode::Off;
        self.update(|d| mode = d.queue.cycle_repeat());
        mode
    }

    pub fn set_repeat(&self, mode: RepeatMode) {
        self.update(|d| d.queue.set_repeat(mode));
    }

    /// Mueve una pista dentro de la cola conservando la pista actual.
    pub fn move_queue_item(&self, from: usize, to: usize) -> bool {
        let mut moved = false;
        self.update(|d| moved = d.queue.move_track(from, to));
        moved
    }

    /// Alterna el favorito de la pista actual y devuelve la ruta y el estado
    /// para que la capa de persistencia lo guarde.
    pub fn toggle_favorite(&self) -> Option<(std::path::PathBuf, bool)> {
        let mut result = None;
        self.update(|d| {
            let Some(current) = d.queue.current_mut() else {
                return;
            };
            current.favorite = !current.favorite;
            let path = current.path.clone();
            let favorite = current.favorite;
            if let Some(track) = d.library.iter_mut().find(|track| track.path == path) {
                track.favorite = favorite;
            }
            result = Some((path, favorite));
        });
        result
    }

    pub fn snapshot(&self) -> PlayerData {
        let data = self.inner.data.borrow();
        PlayerData {
            queue: data.queue.clone(),
            playing: data.playing,
            position: data.position,
            duration: data.duration,
            volume: data.volume,
            muted: data.muted,
            error: data.error.clone(),
            library: data.library.clone(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn model_with_tracks(n: usize) -> PlayerModel {
        let model = PlayerModel::from_settings(&Settings::default());
        let tracks: Vec<Track> = (0..n)
            .map(|i| Track::from_path(&PathBuf::from(format!("/tmp/{i}.mp3"))))
            .collect();
        model.set_queue(tracks, 0);
        model
    }

    #[test]
    fn initialized_from_settings() {
        let settings = Settings {
            volume: 0.25,
            shuffle: true,
            repeat: RepeatMode::All,
            ..Settings::default()
        };
        let model = PlayerModel::from_settings(&settings);
        let data = model.snapshot();
        assert_eq!(data.volume, 0.25);
        assert!(data.queue.shuffle());
        assert_eq!(data.queue.repeat(), RepeatMode::All);
    }

    #[test]
    fn volume_change_unmutes_and_clamps() {
        let model = PlayerModel::from_settings(&Settings::default());
        model.set_muted(true);
        model.set_volume(2.0);
        let data = model.snapshot();
        assert_eq!(data.volume, 1.0);
        assert!(!data.muted);
    }

    #[test]
    fn advance_updates_current_and_position() {
        let model = model_with_tracks(3);
        let next = model.advance(AdvanceReason::Manual).unwrap();
        assert_eq!(next.path, PathBuf::from("/tmp/1.mp3"));
        let data = model.snapshot();
        assert_eq!(data.queue.current_index(), Some(1));
        assert_eq!(data.position, 0.0);
    }

    #[test]
    fn listeners_are_notified() {
        let model = model_with_tracks(1);
        let calls = Rc::new(RefCell::new(0));
        let calls_clone = calls.clone();
        model.subscribe(move |_| *calls_clone.borrow_mut() += 1);
        model.set_playing(true);
        assert_eq!(*calls.borrow(), 1);
    }

    #[test]
    fn position_listener_receives_duration() {
        let model = model_with_tracks(1);
        model.set_duration(Some(120.0));
        let received = Rc::new(RefCell::new(None));
        let received_clone = received.clone();
        model.subscribe_position(move |pos, dur| {
            *received_clone.borrow_mut() = Some((pos, dur));
        });
        model.update_position(42.0);
        assert_eq!(*received.borrow(), Some((42.0, Some(120.0))));
    }

    #[test]
    fn restores_saved_queue_and_index() {
        let settings = Settings {
            queue_paths: vec![
                PathBuf::from("/tmp/a.mp3"),
                PathBuf::from("/tmp/b.mp3"),
                PathBuf::from("/tmp/c.mp3"),
            ],
            queue_index: Some(1),
            ..Settings::default()
        };
        let model = PlayerModel::from_settings(&settings);
        let data = model.snapshot();
        assert_eq!(data.queue.len(), 3);
        assert_eq!(data.queue.current_index(), Some(1));
        assert_eq!(
            data.queue.current().unwrap().path,
            PathBuf::from("/tmp/b.mp3")
        );
        assert!(
            !data.playing,
            "una cola restaurada no debe auto-reproducirse"
        );
    }

    #[test]
    fn toggle_favorite_updates_queue_and_library() {
        let model = model_with_tracks(2);
        let library = model.snapshot().queue.tracks().to_vec();
        model.set_library(library);
        let result = model.toggle_favorite().unwrap();
        assert_eq!(result.0, PathBuf::from("/tmp/0.mp3"));
        assert!(result.1);
        let data = model.snapshot();
        assert!(data.current().unwrap().favorite);
        assert!(data.library[0].favorite);
        let second = model.toggle_favorite().unwrap();
        assert!(!second.1);
        assert!(!model.snapshot().current().unwrap().favorite);
    }

    #[test]
    fn progress_never_divides_by_zero() {
        let data = PlayerData {
            queue: PlayQueue::new(),
            playing: false,
            position: 10.0,
            duration: Some(0.0),
            volume: 1.0,
            muted: false,
            error: None,
            library: Vec::new(),
        };
        assert_eq!(data.progress(), 0.0);
    }
}
