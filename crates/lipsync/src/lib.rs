mod dice;
mod error;
mod gestures;
mod keys;
mod loudness;
mod mouth_shape;
mod performance;
mod phoneme_track;
mod recognizer;
mod speech;
mod speech_curves;
mod speech_target;
#[cfg(test)]
mod test_helper;

pub use error::{Error, Result};
pub use gestures::{dialogue_curve, gesture_curves};
pub use mouth_shape::MouthShape;
pub use performance::{PerformanceOptions, animate};
pub use phoneme_track::{PhonemeTrack, TimedPhoneme};
pub use recognizer::{PhonemeRecognizer, PhonemeScores};
pub use speech::{SAMPLE_RATE, Speech};
pub use speech_curves::speech_curves;
pub use speech_target::SpeechTarget;
