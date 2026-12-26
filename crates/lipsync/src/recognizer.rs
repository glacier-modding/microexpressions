use std::ops::Range;
use std::path::Path;

use ort::session::Session;
use ort::value::Tensor;

use crate::speech::SAMPLE_RATE;
use crate::{Error, Result, Speech};

const BLANK_NAME: &str = "<pad>";
const SAMPLES_PER_FRAME: usize = 320;
const SAMPLES_HEARD_PER_FRAME: usize = 400;
const LONGEST_STRETCH: usize = 15 * SAMPLE_RATE as usize;
const SHORTEST_STRETCH: usize = SAMPLE_RATE as usize;
const CUT_SOUGHT_OVER: usize = 5 * SAMPLE_RATE as usize;
const QUIET_MEASURED_OVER: usize = SAMPLE_RATE as usize / 10;

pub struct PhonemeRecognizer {
    session: Session,
    phonemes: Vec<String>,
    blank: usize,
}

/// How strongly each stretch of the speech sounds like each phoneme.
#[derive(Clone, Debug, PartialEq)]
pub struct PhonemeScores {
    pub(crate) phonemes: Vec<String>,
    pub(crate) blank: usize,
    pub(crate) frame_count: usize,
    pub(crate) log_probabilities: Vec<f32>,
}

impl PhonemeRecognizer {
    pub fn load(model: &Path, vocabulary: &Path) -> Result<Self> {
        let phonemes = phonemes_by_token(vocabulary)?;
        let blank = phonemes
            .iter()
            .position(|phoneme| phoneme == BLANK_NAME)
            .ok_or_else(|| Error::Vocabulary(format!("it has no {BLANK_NAME} entry")))?;
        let environment = ort::init().with_name("lipsync").build()?;
        let session = Session::builder(&environment)?.commit_from_file(model)?;
        Ok(Self {
            session,
            phonemes,
            blank,
        })
    }

    /// Long speech is heard a stretch at a time: hearing it whole takes time and memory that grow
    /// with the square of its length.
    pub fn recognize(&mut self, speech: &Speech) -> Result<PhonemeScores> {
        let token_count = self.phonemes.len();
        let mut certainly_silent = vec![f32::NEG_INFINITY; token_count];
        certainly_silent[self.blank] = 0.0;

        let mut log_probabilities = Vec::new();
        for stretch in stretches_heard_at_once(speech.samples()) {
            let frames_before_stretch = stretch.start / SAMPLES_PER_FRAME;
            while log_probabilities.len() < frames_before_stretch * token_count {
                log_probabilities.extend_from_slice(&certainly_silent);
            }
            log_probabilities.truncate(frames_before_stretch * token_count);
            if stretch.len() >= SAMPLES_HEARD_PER_FRAME {
                log_probabilities.extend(self.heard_in(&speech.samples()[stretch])?);
            }
        }
        Ok(PhonemeScores {
            phonemes: self.phonemes.clone(),
            blank: self.blank,
            frame_count: log_probabilities.len() / token_count,
            log_probabilities,
        })
    }

    fn heard_in(&mut self, samples: &[f32]) -> Result<Vec<f32>> {
        let samples = normalized(samples);
        let input = Tensor::from_array(([1, samples.len()], samples))?;
        let outputs = self.session.run(ort::inputs![input])?;
        let (shape, logits) = outputs[0].try_extract_tensor::<f32>()?;

        let token_count = self.phonemes.len();
        debug_assert_eq!(shape.last().copied(), Some(token_count as i64));
        Ok(logits
            .chunks_exact(token_count)
            .flat_map(log_softmax)
            .collect())
    }
}

/// Each stretch but the last ends on a frame boundary, at the quietest moment of its final
/// seconds, so that words are rarely cut in two.
fn stretches_heard_at_once(samples: &[f32]) -> Vec<Range<usize>> {
    let mut stretches = Vec::new();
    let mut start = 0;
    while samples.len() - start > LONGEST_STRETCH + SHORTEST_STRETCH {
        let latest_cut = start + LONGEST_STRETCH;
        let cut = (latest_cut - CUT_SOUGHT_OVER..=latest_cut)
            .step_by(SAMPLES_PER_FRAME)
            .min_by(|one, other| {
                loudness_around(samples, *one).total_cmp(&loudness_around(samples, *other))
            })
            .unwrap_or(latest_cut);
        stretches.push(start..cut);
        start = cut;
    }
    stretches.push(start..samples.len());
    stretches
}

fn loudness_around(samples: &[f32], moment: usize) -> f32 {
    samples[moment.saturating_sub(QUIET_MEASURED_OVER / 2)
        ..(moment + QUIET_MEASURED_OVER / 2).min(samples.len())]
        .iter()
        .map(|sample| sample * sample)
        .sum()
}

impl PhonemeScores {
    pub fn frame_count(&self) -> usize {
        self.frame_count
    }

    pub fn frame(&self, index: usize) -> &[f32] {
        let token_count = self.phonemes.len();
        &self.log_probabilities[index * token_count..][..token_count]
    }

    /// The moment at the middle of what a frame hears.
    pub fn time_of_frame(frame: f32) -> f32 {
        (frame * SAMPLES_PER_FRAME as f32 + SAMPLES_HEARD_PER_FRAME as f32 / 2.0)
            / SAMPLE_RATE as f32
    }
}

fn phonemes_by_token(vocabulary: &Path) -> Result<Vec<String>> {
    let text = std::fs::read_to_string(vocabulary).map_err(|source| Error::File {
        path: vocabulary.to_owned(),
        source,
    })?;
    let tokens: std::collections::HashMap<String, usize> =
        serde_json::from_str(&text).map_err(|error| Error::Vocabulary(error.to_string()))?;
    let mut phonemes = vec![String::new(); tokens.len()];
    for (phoneme, token) in tokens {
        *phonemes
            .get_mut(token)
            .ok_or_else(|| Error::Vocabulary(format!("token {token} is out of range")))? = phoneme;
    }
    Ok(phonemes)
}

fn normalized(samples: &[f32]) -> Vec<f32> {
    let count = samples.len() as f32;
    let mean = samples.iter().sum::<f32>() / count;
    let variance = samples
        .iter()
        .map(|sample| (sample - mean).powi(2))
        .sum::<f32>()
        / count;
    let deviation = (variance + 1e-7).sqrt();
    samples
        .iter()
        .map(|sample| (sample - mean) / deviation)
        .collect()
}

fn log_softmax(logits: &[f32]) -> impl Iterator<Item = f32> + '_ {
    let highest = logits.iter().copied().fold(f32::NEG_INFINITY, f32::max);
    let log_total = logits
        .iter()
        .map(|logit| (logit - highest).exp())
        .sum::<f32>()
        .ln()
        + highest;
    logits.iter().map(move |logit| logit - log_total)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalized_audio_is_centred_with_unit_spread() {
        let samples = normalized(&[0.1, 0.3, 0.5, 0.7]);
        let mean = samples.iter().sum::<f32>() / 4.0;
        let spread = (samples.iter().map(|sample| sample * sample).sum::<f32>() / 4.0).sqrt();

        assert!(mean.abs() < 1e-6);
        assert!((spread - 1.0).abs() < 1e-3);
    }

    fn speech_with_pauses(seconds: usize, pauses: &[(f32, f32)]) -> Vec<f32> {
        (0..seconds * SAMPLE_RATE as usize)
            .map(|index| {
                let time = index as f32 / SAMPLE_RATE as f32;
                let paused = pauses
                    .iter()
                    .any(|(from, until)| (*from..*until).contains(&time));
                if paused {
                    0.0
                } else {
                    (time * 200.0 * std::f32::consts::TAU).sin()
                }
            })
            .collect()
    }

    #[test]
    fn short_speech_is_heard_in_one_stretch() {
        let samples = speech_with_pauses(12, &[(5.0, 5.5)]);
        let stretches = stretches_heard_at_once(&samples);

        assert_eq!(stretches.len(), 1);
        assert_eq!(stretches[0], 0..samples.len());
    }

    #[test]
    fn long_speech_is_cut_in_its_pauses() {
        let samples = speech_with_pauses(40, &[(12.0, 12.4), (26.2, 26.5)]);
        let stretches = stretches_heard_at_once(&samples);
        let seconds = |sample: usize| sample as f32 / SAMPLE_RATE as f32;

        assert_eq!(stretches.len(), 3);
        assert!((12.0..12.4).contains(&seconds(stretches[0].end)));
        assert!((26.2..26.5).contains(&seconds(stretches[1].end)));
        assert_eq!(stretches[2].end, samples.len());
        for pair in stretches.windows(2) {
            assert_eq!(pair[0].end, pair[1].start);
            assert_eq!(pair[1].start % SAMPLES_PER_FRAME, 0);
        }
    }

    #[test]
    fn no_stretch_is_longer_than_can_be_heard_at_once_even_without_pauses() {
        let samples = speech_with_pauses(61, &[]);
        for stretch in stretches_heard_at_once(&samples) {
            assert!(stretch.len() <= LONGEST_STRETCH + SHORTEST_STRETCH);
            assert!(stretch.len() >= SHORTEST_STRETCH);
        }
    }

    #[test]
    fn log_probabilities_of_a_frame_sum_to_one() {
        let total: f32 = log_softmax(&[2.0, -1.0, 0.5]).map(f32::exp).sum();
        assert!((total - 1.0).abs() < 1e-6);
    }
}
