//! Keyframe tracks. Each key stores the easing used *from* it to the next key,
//! matching how CSS keyframes and most NLEs behave.

use crate::color::Rgba;
use crate::easing::Easing;
use serde::{Deserialize, Serialize};

pub trait Lerp: Copy {
    fn lerp(a: Self, b: Self, t: f32) -> Self;
}

impl Lerp for f32 {
    fn lerp(a: f32, b: f32, t: f32) -> f32 {
        a + (b - a) * t
    }
}

impl Lerp for Rgba {
    fn lerp(a: Rgba, b: Rgba, t: f32) -> Rgba {
        a.lerp(b, t)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Key<T> {
    /// Seconds (relative to whatever the track is anchored to).
    pub t: f64,
    pub v: T,
    #[serde(default)]
    pub ease: Easing,
}

impl<T> Key<T> {
    pub fn new(t: f64, v: T, ease: Easing) -> Self {
        Self { t, v, ease }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Track<T> {
    keys: Vec<Key<T>>,
}

impl<T> Default for Track<T> {
    fn default() -> Self {
        Self { keys: Vec::new() }
    }
}

impl<T: Lerp> Track<T> {
    pub fn new(mut keys: Vec<Key<T>>) -> Self {
        keys.retain(|k| k.t.is_finite());
        keys.sort_by(|a, b| a.t.total_cmp(&b.t));
        Self { keys }
    }

    pub fn constant(v: T) -> Self {
        Self { keys: vec![Key::new(0.0, v, Easing::Linear)] }
    }

    pub fn keys(&self) -> &[Key<T>] {
        &self.keys
    }

    pub fn is_empty(&self) -> bool {
        self.keys.is_empty()
    }

    pub fn len(&self) -> usize {
        self.keys.len()
    }

    /// Time of the last key (0 if empty).
    pub fn end(&self) -> f64 {
        self.keys.last().map(|k| k.t).unwrap_or(0.0)
    }

    /// Inserts a key, replacing any key within half a millisecond of `t`.
    /// Returns its index.
    pub fn insert(&mut self, key: Key<T>) -> usize {
        if !key.t.is_finite() {
            return self.keys.len().saturating_sub(1);
        }
        if let Some(i) = self.keys.iter().position(|k| (k.t - key.t).abs() < 5e-4) {
            self.keys[i] = key;
            return i;
        }
        let i = self.keys.partition_point(|k| k.t < key.t);
        self.keys.insert(i, key);
        i
    }

    pub fn remove(&mut self, index: usize) -> Option<Key<T>> {
        (index < self.keys.len()).then(|| self.keys.remove(index))
    }

    /// Moves a key in time, keeping order. Returns the key's new index.
    pub fn move_key(&mut self, index: usize, t: f64) -> usize {
        if index >= self.keys.len() || !t.is_finite() {
            return index;
        }
        let mut k = self.keys.remove(index);
        k.t = t;
        let i = self.keys.partition_point(|x| x.t < t);
        self.keys.insert(i, k);
        i
    }

    pub fn get_mut(&mut self, index: usize) -> Option<&mut Key<T>> {
        self.keys.get_mut(index)
    }

    /// Samples the track. Before the first key returns the first value; after
    /// the last key returns the last value. Returns None for an empty track.
    pub fn sample(&self, t: f64) -> Option<T> {
        let keys = &self.keys;
        let first = keys.first()?;
        if t.is_nan() || t <= first.t {
            return Some(first.v);
        }
        let last = keys.last()?;
        if t >= last.t {
            return Some(last.v);
        }
        // First key strictly after t
        let i = keys.partition_point(|k| k.t <= t);
        let a = &keys[i - 1];
        let b = &keys[i];
        let span = b.t - a.t;
        if span <= 0.0 {
            return Some(b.v);
        }
        let p = ((t - a.t) / span) as f32;
        Some(T::lerp(a.v, b.v, a.ease.eval(p)))
    }

    pub fn sample_or(&self, t: f64, default: T) -> T {
        self.sample(t).unwrap_or(default)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sample_basics() {
        let tr = Track::new(vec![Key::new(0.0, 0.0f32, Easing::Linear), Key::new(1.0, 10.0, Easing::Linear)]);
        assert_eq!(tr.sample(-1.0), Some(0.0));
        assert_eq!(tr.sample(0.5), Some(5.0));
        assert_eq!(tr.sample(2.0), Some(10.0));
        assert_eq!(Track::<f32>::default().sample(0.0), None);
    }

    #[test]
    fn hold_and_flat_segments() {
        let tr = Track::new(vec![
            Key::new(0.0, 1.0f32, Easing::Hold),
            Key::new(0.42, 0.0, Easing::Linear),
            Key::new(0.42, 5.0, Easing::Linear),
        ]);
        assert_eq!(tr.sample(0.2), Some(1.0));
    }

    #[test]
    fn unsorted_and_nan_keys() {
        let tr = Track::new(vec![
            Key::new(1.0, 1.0f32, Easing::Linear),
            Key::new(f64::NAN, 99.0, Easing::Linear),
            Key::new(0.0, 0.0, Easing::Linear),
        ]);
        assert_eq!(tr.len(), 2);
        assert_eq!(tr.sample(0.25), Some(0.25));
        assert_eq!(tr.sample(f64::NAN), Some(0.0));
    }

    #[test]
    fn insert_replace_move() {
        let mut tr = Track::<f32>::default();
        tr.insert(Key::new(1.0, 1.0, Easing::Linear));
        tr.insert(Key::new(0.0, 0.0, Easing::Linear));
        assert_eq!(tr.insert(Key::new(1.0001, 7.0, Easing::Linear)), 1);
        assert_eq!(tr.len(), 2);
        assert_eq!(tr.sample(1.0001), Some(7.0));
        let i = tr.move_key(0, 2.0);
        assert_eq!(i, 1);
        assert_eq!(tr.keys()[0].v, 7.0);
        assert!(tr.remove(5).is_none());
    }
}
