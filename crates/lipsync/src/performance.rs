use fxarchive::AnimCurve;

use crate::gestures::{dialogue_curve, gesture_curves};
use crate::phoneme_track::PhonemeTrack;
use crate::speech::Speech;
use crate::speech_curves::speech_curves;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PerformanceOptions {
    /// How fully the mouth forms each sound. At 1 it moves as far as in the game's own lines.
    pub articulation: f32,
    /// How far the head and face move besides the mouth. At 0 they stay still.
    pub liveliness: f32,
    /// The same seed always gives the same head and face movement for the same audio.
    pub seed: u64,
}

impl Default for PerformanceOptions {
    fn default() -> Self {
        Self {
            articulation: 1.0,
            liveliness: 1.0,
            seed: 0,
        }
    }
}

/// Every curve of a spoken line: the mouth first, then the face and head around it.
pub fn animate(
    speech: &Speech,
    phonemes: &PhonemeTrack,
    options: &PerformanceOptions,
) -> Vec<AnimCurve> {
    let mut curves = speech_curves(speech, phonemes, options.articulation);
    curves.push(dialogue_curve(speech.duration()));
    curves.extend(gesture_curves(speech, options));
    curves
}
