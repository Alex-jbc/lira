use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};
use std::time::Duration;

use gst::prelude::*;

use crate::app::state::PlayerModel;
use crate::audio::{AudioError, describe_error};
use crate::library::model::Track;
use crate::playlist::queue::AdvanceReason;

struct Inner {
    model: PlayerModel,
    playbin: Option<gst::Element>,
    volume: Cell<f64>,
    muted: Cell<bool>,
    /// Hay un URI cargado y listo para pausar/reanudar. Si es `false`, pulsar
    /// Reproducir debe cargar la pista actual antes de cambiar de estado.
    has_media: Cell<bool>,
    /// El guardia mantiene vivo el bus watch; al soltarlo se desconecta.
    bus_guard: RefCell<Option<gst::bus::BusWatchGuard>>,
    position_timer: RefCell<Option<glib::SourceId>>,
}

/// Envoltorio clonable del motor; los métodos son llamables desde el hilo de
/// GTK. Si GStreamer no está disponible, el motor queda inerte y reporta el
/// error en el modelo para que la interfaz lo muestre.
#[derive(Clone)]
pub struct AudioEngine {
    inner: Rc<Inner>,
}

impl AudioEngine {
    pub fn new(model: PlayerModel) -> Self {
        let playbin = match Self::build_playbin() {
            Ok(element) => Some(element),
            Err(err) => {
                log::error!("{err}");
                model.set_error(Some(err.to_string()));
                None
            }
        };

        let snapshot = model.snapshot();
        let inner = Rc::new(Inner {
            model,
            playbin,
            volume: Cell::new(snapshot.volume),
            muted: Cell::new(snapshot.muted),
            has_media: Cell::new(false),
            bus_guard: RefCell::new(None),
            position_timer: RefCell::new(None),
        });
        let engine = Self { inner };
        engine.attach_bus_watch();
        engine.start_position_polling(Duration::from_millis(250));
        engine.apply_volume();
        engine
    }

    fn build_playbin() -> Result<gst::Element, AudioError> {
        gst::init().map_err(|e| AudioError::Init(e.to_string()))?;
        gst::ElementFactory::make("playbin3")
            .build()
            .or_else(|_| gst::ElementFactory::make("playbin").build())
            .map_err(|_| AudioError::MissingPlaybin)
    }

    fn attach_bus_watch(&self) {
        let Some(playbin) = &self.inner.playbin else {
            return;
        };
        let Some(bus) = playbin.bus() else {
            return;
        };
        let weak: Weak<Inner> = Rc::downgrade(&self.inner);
        let result = bus.add_watch_local(move |_, msg| {
            if let Some(inner) = weak.upgrade() {
                inner.handle_message(msg);
            }
            glib::ControlFlow::Continue
        });
        match result {
            Ok(guard) => *self.inner.bus_guard.borrow_mut() = Some(guard),
            Err(err) => log::warn!("no se pudo observar el bus de GStreamer: {err}"),
        }
    }

    #[cfg(windows)]
    pub(crate) fn set_widget_mode(&self, active: bool) {
        self.start_position_polling(Duration::from_millis(if active { 1000 } else { 250 }));
    }

    fn start_position_polling(&self, interval: Duration) {
        if let Some(timer) = self.inner.position_timer.take() {
            timer.remove();
        }
        let weak = Rc::downgrade(&self.inner);
        let timer = glib::timeout_add_local(interval, move || {
            let Some(inner) = weak.upgrade() else {
                return glib::ControlFlow::Break;
            };
            if inner.model.is_playing()
                && let Some(playbin) = &inner.playbin
            {
                if let Some(position) = playbin.query_position::<gst::ClockTime>() {
                    inner.model.update_position(position.seconds_f64());
                }
                if let Some(duration) = playbin.query_duration::<gst::ClockTime>() {
                    let seconds = duration.seconds_f64();
                    if seconds > 0.0 {
                        inner.model.set_duration(Some(seconds));
                    }
                }
            }
            glib::ControlFlow::Continue
        });
        self.inner.position_timer.replace(Some(timer));
    }

    /// Reproduce una pista local.
    pub fn play_track(&self, track: &Track) -> Result<(), AudioError> {
        let uri = glib::filename_to_uri(&track.path, None).map_err(|e| AudioError::Playback {
            path: track.path.display().to_string(),
            reason: e.to_string(),
        })?;
        self.play_uri(uri.as_str())
    }

    /// Reproduce una URI (`file://…`).
    pub fn play_uri(&self, uri: &str) -> Result<(), AudioError> {
        let Some(playbin) = &self.inner.playbin else {
            return Err(AudioError::MissingPlaybin);
        };
        self.inner.has_media.set(false);
        playbin.set_state(gst::State::Ready).ok();
        playbin.set_property("uri", uri);
        if let Err(err) = playbin.set_state(gst::State::Playing) {
            let reason = err.to_string();
            self.inner.model.set_playing(false);
            return Err(AudioError::Playback {
                path: uri.to_string(),
                reason,
            });
        }
        self.inner.has_media.set(true);
        self.inner.model.update(|d| {
            d.error = None;
            d.position = 0.0;
        });
        self.inner.model.set_playing(true);
        self.apply_volume();
        Ok(())
    }

    pub fn toggle(&self) {
        self.set_playing(!self.inner.model.is_playing());
    }

    pub fn set_playing(&self, play: bool) {
        // Una cola restaurada tiene pista actual, pero playbin aún no tiene
        // URI. Poner PLAYING directamente falla con "Element failed to change
        // its state"; hay que cargar la pista primero.
        if play
            && !self.inner.has_media.get()
            && let Some(track) = self.inner.model.current_track()
        {
            if let Err(err) = self.play_track(&track) {
                self.fail(&err);
            }
            return;
        }
        let Some(playbin) = &self.inner.playbin else {
            return;
        };
        let state = if play {
            gst::State::Playing
        } else {
            gst::State::Paused
        };
        if let Err(err) = playbin.set_state(state) {
            self.inner
                .model
                .set_error(Some(format!("No se pudo cambiar el estado: {err}")));
            return;
        }
        self.inner.model.set_playing(play);
    }

    pub fn stop(&self) {
        if let Some(playbin) = &self.inner.playbin {
            playbin.set_state(gst::State::Null).ok();
        }
        self.inner.has_media.set(false);
        self.inner.model.set_playing(false);
        self.inner.model.update_position(0.0);
    }

    /// Busca una posición absoluta en segundos.
    pub fn seek(&self, seconds: f64) {
        let Some(playbin) = &self.inner.playbin else {
            return;
        };
        let clamped = seconds.max(0.0);
        let position = gst::ClockTime::from_mseconds((clamped * 1000.0).round() as u64);
        if playbin
            .seek_simple(gst::SeekFlags::FLUSH | gst::SeekFlags::ACCURATE, position)
            .is_ok()
        {
            self.inner.model.update_position(clamped);
        }
    }

    pub fn seek_fraction(&self, fraction: f64) {
        if let Some(duration) = self.inner.model.duration() {
            self.seek(duration * fraction.clamp(0.0, 1.0));
        }
    }

    pub fn set_volume(&self, volume: f64) {
        self.inner.model.set_volume(volume);
        self.sync_from_model();
    }

    pub fn toggle_mute(&self) {
        self.inner.model.toggle_mute();
        self.sync_from_model();
    }

    /// Siguiente pista solicitada por el usuario.
    pub fn next(&self) {
        if let Some(track) = self.inner.model.advance(AdvanceReason::Manual)
            && let Err(err) = self.play_track(&track)
        {
            self.fail(&err);
        }
    }

    pub fn previous(&self) {
        if let Some(track) = self.inner.model.previous() {
            self.seek(0.0);
            if let Err(err) = self.play_track(&track) {
                self.fail(&err);
            }
        } else {
            self.seek(0.0);
        }
    }

    pub fn play_index(&self, index: usize) {
        if let Some(track) = self.inner.model.jump_to(index)
            && let Err(err) = self.play_track(&track)
        {
            self.fail(&err);
        }
    }

    fn fail(&self, err: &AudioError) {
        log::warn!("{err}");
        self.inner.model.set_error(Some(err.to_string()));
        self.inner.model.set_playing(false);
    }

    fn sync_from_model(&self) {
        let data = self.inner.model.snapshot();
        self.inner.volume.set(data.volume);
        self.inner.muted.set(data.muted);
        self.apply_volume();
    }

    fn apply_volume(&self) {
        if let Some(playbin) = &self.inner.playbin {
            let value = if self.inner.muted.get() {
                0.0
            } else {
                self.inner.volume.get()
            };
            playbin.set_property("volume", value);
        }
    }
}

impl Drop for Inner {
    fn drop(&mut self) {
        // GStreamer exige volver a NULL antes de liberar el pipeline.
        if let Some(playbin) = &self.playbin {
            playbin.set_state(gst::State::Null).ok();
        }
    }
}

impl Inner {
    fn handle_message(&self, msg: &gst::Message) {
        match msg.view() {
            gst::MessageView::Eos(_) => self.on_eos(),
            gst::MessageView::Error(err) => {
                let text = describe_error(&err.error(), err.debug().as_deref());
                log::warn!("GStreamer: {text}");
                self.has_media.set(false);
                self.model.set_error(Some(text));
                self.model.set_playing(false);
            }
            _ => {}
        }
    }

    fn on_eos(&self) {
        if let Some(next) = self.model.advance(AdvanceReason::TrackEnded) {
            let uri = glib::filename_to_uri(&next.path, None);
            match (uri, &self.playbin) {
                (Ok(uri), Some(playbin)) => {
                    playbin.set_state(gst::State::Ready).ok();
                    playbin.set_property("uri", uri.as_str());
                    if playbin.set_state(gst::State::Playing).is_err() {
                        self.has_media.set(false);
                        self.model.set_playing(false);
                    } else {
                        self.has_media.set(true);
                    }
                }
                _ => {
                    self.has_media.set(false);
                    self.model.set_playing(false);
                }
            }
        } else {
            self.has_media.set(false);
            self.model.set_playing(false);
            if let Some(duration) = self.model.duration() {
                self.model.update_position(duration);
            }
        }
    }
}
