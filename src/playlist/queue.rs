//! Cola de reproducción: orden, aleatorio y repetición.
//!
//! Toda la lógica es pura (salvo el generador pseudoaleatorio) y está cubierta
//! por pruebas unitarias, de modo que el comportamiento de "siguiente" y
//! "anterior" sea verificable sin interfaz ni audio.

use serde::{Deserialize, Serialize};

use crate::library::model::Track;
use crate::utils::rng::Rng;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RepeatMode {
    #[default]
    Off,
    One,
    All,
}

impl RepeatMode {
    pub fn next(self) -> Self {
        match self {
            Self::Off => Self::All,
            Self::All => Self::One,
            Self::One => Self::Off,
        }
    }

    pub fn icon_name(self) -> &'static str {
        match self {
            Self::Off | Self::All => "media-playlist-repeat-symbolic",
            Self::One => "media-playlist-repeat-song-symbolic",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Off => "Repetición desactivada",
            Self::All => "Repetir cola",
            Self::One => "Repetir canción",
        }
    }
}

/// Motivo del salto: condiciona la repetición de una sola canción.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AdvanceReason {
    /// El usuario pulsó "siguiente".
    Manual,
    /// GStreamer llegó al final de la pista.
    TrackEnded,
}

#[derive(Clone, Debug)]
pub struct PlayQueue {
    tracks: Vec<Track>,
    current: Option<usize>,
    shuffle: bool,
    repeat: RepeatMode,
    shuffle_order: Vec<usize>,
    shuffle_pos: usize,
    history: Vec<usize>,
    rng: Rng,
}

impl Default for PlayQueue {
    fn default() -> Self {
        Self::new()
    }
}

impl PlayQueue {
    pub fn new() -> Self {
        Self {
            tracks: Vec::new(),
            current: None,
            shuffle: false,
            repeat: RepeatMode::Off,
            shuffle_order: Vec::new(),
            shuffle_pos: 0,
            history: Vec::new(),
            rng: Rng::default(),
        }
    }

    pub fn tracks(&self) -> &[Track] {
        &self.tracks
    }

    pub fn tracks_mut(&mut self) -> &mut [Track] {
        &mut self.tracks
    }

    pub fn is_empty(&self) -> bool {
        self.tracks.is_empty()
    }

    pub fn len(&self) -> usize {
        self.tracks.len()
    }

    pub fn current_index(&self) -> Option<usize> {
        self.current
    }

    pub fn current(&self) -> Option<&Track> {
        self.current.and_then(|i| self.tracks.get(i))
    }

    pub fn current_mut(&mut self) -> Option<&mut Track> {
        self.current.and_then(|i| self.tracks.get_mut(i))
    }

    pub fn shuffle(&self) -> bool {
        self.shuffle
    }

    pub fn repeat(&self) -> RepeatMode {
        self.repeat
    }

    pub fn set_repeat(&mut self, mode: RepeatMode) {
        self.repeat = mode;
    }

    /// Reemplaza la cola. `start` selecciona la pista inicial.
    pub fn set_tracks(&mut self, tracks: Vec<Track>, start: usize) {
        self.tracks = tracks;
        self.history.clear();
        if self.tracks.is_empty() {
            self.current = None;
            self.shuffle_order.clear();
            self.shuffle_pos = 0;
            return;
        }
        let start = start.min(self.tracks.len() - 1);
        self.current = Some(start);
        self.rebuild_shuffle_order();
    }

    /// Añade pistas al final sin interrumpir la reproducción actual.
    pub fn extend(&mut self, tracks: impl IntoIterator<Item = Track>) {
        let first_new = self.tracks.len();
        self.tracks.extend(tracks);
        if self.current.is_none() && first_new < self.tracks.len() {
            self.current = Some(first_new);
        }
        self.rebuild_shuffle_order();
    }

    pub fn clear(&mut self) {
        self.tracks.clear();
        self.current = None;
        self.history.clear();
        self.shuffle_order.clear();
        self.shuffle_pos = 0;
    }

    /// Elimina una pista por índice, ajustando la posición actual.
    /// Si se elimina la que suena, la reproducción debe detenerse o saltar;
    /// el llamador decide usando el índice devuelto.
    pub fn remove(&mut self, index: usize) -> Option<Track> {
        if index >= self.tracks.len() {
            return None;
        }
        let removed = self.tracks.remove(index);
        self.current = match self.current {
            Some(c) if c == index => {
                if self.tracks.is_empty() {
                    None
                } else {
                    Some(c.min(self.tracks.len() - 1))
                }
            }
            Some(c) if c > index => Some(c - 1),
            other => other,
        };
        self.history.clear();
        self.rebuild_shuffle_order();
        Some(removed)
    }

    /// Reordena una pista dentro de la cola. Devuelve `false` si los índices
    /// no son válidos o no cambian nada.
    pub fn move_track(&mut self, from: usize, to: usize) -> bool {
        if from >= self.tracks.len() || to >= self.tracks.len() || from == to {
            return false;
        }
        let track = self.tracks.remove(from);
        self.tracks.insert(to, track);
        if let Some(current) = self.current {
            self.current = Some(reindex_after_move(current, from, to));
        }
        self.history.clear();
        self.rebuild_shuffle_order();
        true
    }

    pub fn set_current(&mut self, index: usize) {
        if index >= self.tracks.len() {
            return;
        }
        if let Some(prev) = self.current
            && prev != index
        {
            self.history.push(prev);
        }
        self.current = Some(index);
        self.sync_shuffle_cursor(index);
    }

    pub fn set_shuffle(&mut self, enabled: bool) {
        if self.shuffle == enabled {
            return;
        }
        self.shuffle = enabled;
        self.rebuild_shuffle_order();
    }

    pub fn toggle_shuffle(&mut self) -> bool {
        self.set_shuffle(!self.shuffle);
        self.shuffle
    }

    pub fn cycle_repeat(&mut self) -> RepeatMode {
        self.repeat = self.repeat.next();
        self.repeat
    }

    /// Índice de la siguiente pista, o `None` si la cola debe detenerse.
    pub fn peek_next(&self, reason: AdvanceReason) -> Option<usize> {
        if self.tracks.is_empty() {
            return None;
        }
        let current = self.current?;
        if reason == AdvanceReason::TrackEnded && self.repeat == RepeatMode::One {
            return Some(current);
        }
        if self.shuffle {
            let next_pos = self.shuffle_pos + 1;
            if next_pos < self.shuffle_order.len() {
                return Some(self.shuffle_order[next_pos]);
            }
            return match self.repeat {
                RepeatMode::All if self.tracks.len() > 1 => {
                    self.shuffle_order.iter().copied().find(|i| *i != current)
                }
                _ => None,
            };
        }
        let next = current + 1;
        if next < self.tracks.len() {
            Some(next)
        } else if self.repeat == RepeatMode::All {
            Some(0)
        } else {
            None
        }
    }

    /// Avanza y devuelve la nueva pista (clonada) junto con su índice.
    pub fn next(&mut self, reason: AdvanceReason) -> Option<(usize, Track)> {
        if self.tracks.is_empty() {
            return None;
        }
        let current = self.current?;
        if reason == AdvanceReason::TrackEnded && self.repeat == RepeatMode::One {
            return Some((current, self.tracks[current].clone()));
        }

        let target = if self.shuffle {
            if self.shuffle_pos + 1 < self.shuffle_order.len() {
                self.shuffle_pos += 1;
                self.shuffle_order[self.shuffle_pos]
            } else if self.repeat == RepeatMode::All && self.tracks.len() > 1 {
                self.reshuffle_after_end();
                self.shuffle_order[0]
            } else {
                return None;
            }
        } else {
            let next = current + 1;
            if next < self.tracks.len() {
                next
            } else if self.repeat == RepeatMode::All {
                0
            } else {
                return None;
            }
        };

        if target != current {
            self.history.push(current);
        }
        self.current = Some(target);
        if self.shuffle {
            self.sync_shuffle_cursor(target);
        }
        self.tracks.get(target).cloned().map(|t| (target, t))
    }

    /// Pista anterior. En aleatorio se usa el historial.
    pub fn previous(&mut self) -> Option<(usize, Track)> {
        if self.tracks.is_empty() {
            return None;
        }
        if self.shuffle {
            while let Some(prev) = self.history.pop() {
                if prev < self.tracks.len() {
                    self.current = Some(prev);
                    self.sync_shuffle_cursor(prev);
                    return self.tracks.get(prev).cloned().map(|t| (prev, t));
                }
            }
            return self
                .current
                .and_then(|c| self.tracks.get(c).cloned().map(|t| (c, t)));
        }
        let current = self.current?;
        let target = if current > 0 {
            current - 1
        } else if self.repeat == RepeatMode::All {
            self.tracks.len() - 1
        } else {
            0
        };
        self.current = Some(target);
        self.tracks.get(target).cloned().map(|t| (target, t))
    }

    // -- Internos -----------------------------------------------------------

    fn rebuild_shuffle_order(&mut self) {
        self.shuffle_order = (0..self.tracks.len()).collect();
        if self.shuffle {
            let Some(current) = self.current else {
                self.rng.shuffle(&mut self.shuffle_order);
                self.shuffle_pos = 0;
                return;
            };
            // La pista actual va primero para no repetirla al activar aleatorio.
            let mut rest: Vec<usize> = (0..self.tracks.len()).filter(|i| *i != current).collect();
            self.rng.shuffle(&mut rest);
            let mut order = Vec::with_capacity(self.tracks.len());
            order.push(current);
            order.extend(rest);
            self.shuffle_order = order;
            self.shuffle_pos = 0;
        } else {
            self.shuffle_pos = 0;
        }
    }

    fn sync_shuffle_cursor(&mut self, index: usize) {
        if !self.shuffle {
            return;
        }
        if let Some(pos) = self.shuffle_order.iter().position(|i| *i == index) {
            self.shuffle_pos = pos;
        } else {
            self.rebuild_shuffle_order();
        }
    }

    /// Primera pista que devolvería una nueva barajada (sin consumirla).
    fn reshuffle_after_end(&mut self) {
        let previous = self.current;
        let mut order: Vec<usize> = (0..self.tracks.len()).collect();
        self.rng.shuffle(&mut order);
        if order.len() > 1 && Some(order[0]) == previous {
            order.swap(0, 1);
        }
        self.shuffle_order = order;
        self.shuffle_pos = 0;
    }
}

fn reindex_after_move(index: usize, from: usize, to: usize) -> usize {
    if index == from {
        to
    } else if from < to && index > from && index <= to {
        index - 1
    } else if to < from && index >= to && index < from {
        index + 1
    } else {
        index
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn tracks(n: usize) -> Vec<Track> {
        (0..n)
            .map(|i| {
                let mut t = Track::from_path(&PathBuf::from(format!("/tmp/{i}.mp3")));
                t.title = format!("Pista {i}");
                t
            })
            .collect()
    }

    fn queue(n: usize) -> PlayQueue {
        let mut q = PlayQueue::new();
        q.set_tracks(tracks(n), 0);
        q
    }

    #[test]
    fn sequential_next_stops_at_end_when_repeat_off() {
        let mut q = queue(3);
        assert_eq!(q.next(AdvanceReason::Manual).unwrap().0, 1);
        assert_eq!(q.next(AdvanceReason::Manual).unwrap().0, 2);
        assert!(q.next(AdvanceReason::Manual).is_none());
        assert_eq!(
            q.current_index(),
            Some(2),
            "la pista actual no debe perderse"
        );
    }

    #[test]
    fn repeat_all_wraps() {
        let mut q = queue(3);
        q.set_repeat(RepeatMode::All);
        q.set_current(2);
        assert_eq!(q.next(AdvanceReason::TrackEnded).unwrap().0, 0);
    }

    #[test]
    fn repeat_one_holds_only_on_track_end() {
        let mut q = queue(3);
        q.set_repeat(RepeatMode::One);
        assert_eq!(q.next(AdvanceReason::TrackEnded).unwrap().0, 0);
        assert_eq!(q.next(AdvanceReason::Manual).unwrap().0, 1);
    }

    #[test]
    fn previous_at_start_stays_or_wraps() {
        let mut q = queue(3);
        assert_eq!(q.previous().unwrap().0, 0);
        q.set_current(0);
        q.set_repeat(RepeatMode::All);
        assert_eq!(q.previous().unwrap().0, 2);
    }

    #[test]
    fn shuffle_covers_every_track_before_repeating() {
        let mut q = queue(10);
        q.set_shuffle(true);
        let mut seen = vec![q.current_index().unwrap()];
        for _ in 0..9 {
            seen.push(q.next(AdvanceReason::Manual).unwrap().0);
        }
        seen.sort_unstable();
        assert_eq!(seen, (0..10).collect::<Vec<_>>());
        assert!(
            q.next(AdvanceReason::Manual).is_none(),
            "sin repetición debe parar"
        );
    }

    #[test]
    fn shuffle_with_repeat_all_continues() {
        let mut q = queue(5);
        q.set_shuffle(true);
        q.set_repeat(RepeatMode::All);
        for _ in 0..50 {
            assert!(q.next(AdvanceReason::Manual).is_some());
        }
    }

    #[test]
    fn shuffle_previous_uses_history() {
        let mut q = queue(6);
        q.set_shuffle(true);
        let first = q.current_index().unwrap();
        let second = q.next(AdvanceReason::Manual).unwrap().0;
        let third = q.next(AdvanceReason::Manual).unwrap().0;
        assert_eq!(q.previous().unwrap().0, second);
        assert_eq!(q.previous().unwrap().0, first);
        assert_ne!(first, third);
    }

    #[test]
    fn move_track_preserves_current_track() {
        let mut q = queue(4);
        q.set_current(2);
        assert!(q.move_track(3, 0));
        assert_eq!(
            q.current_index(),
            Some(3),
            "la pista actual sigue siendo la misma"
        );
        assert_eq!(q.current().unwrap().title, "Pista 2");
        assert_eq!(q.tracks()[0].title, "Pista 3");
        assert!(!q.move_track(0, 0));
        assert!(!q.move_track(9, 1));
    }

    #[test]
    fn move_track_reindexes_both_directions() {
        let mut q = queue(5);
        q.set_current(4);
        assert!(q.move_track(0, 3));
        assert_eq!(q.current_index(), Some(4));
        assert!(q.move_track(4, 1));
        assert_eq!(q.current_index(), Some(1));
        assert_eq!(q.current().unwrap().title, "Pista 4");
    }

    #[test]
    fn set_tracks_resets_state_and_clamps_start() {
        let mut q = queue(3);
        q.set_tracks(tracks(2), 99);
        assert_eq!(q.len(), 2);
        assert_eq!(q.current_index(), Some(1));
    }

    #[test]
    fn extend_keeps_current() {
        let mut q = queue(2);
        q.set_current(1);
        q.extend(tracks(3));
        assert_eq!(q.len(), 5);
        assert_eq!(q.current_index(), Some(1));
    }

    #[test]
    fn remove_adjusts_current() {
        let mut q = queue(4);
        q.set_current(2);
        q.remove(0);
        assert_eq!(q.current_index(), Some(1));
        q.remove(1);
        assert_eq!(
            q.current_index(),
            Some(1),
            "se elige la siguiente disponible"
        );
    }

    #[test]
    fn repeat_mode_cycles() {
        let mut q = queue(1);
        assert_eq!(q.cycle_repeat(), RepeatMode::All);
        assert_eq!(q.cycle_repeat(), RepeatMode::One);
        assert_eq!(q.cycle_repeat(), RepeatMode::Off);
    }
}
