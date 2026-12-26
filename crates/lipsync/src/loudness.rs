use std::ops::Range;

use crate::speech::{SAMPLE_RATE, Speech};

const STEP_SECONDS: f32 = 0.01;
const SHORTEST_VOICED_STRETCH_STEPS: usize = 8;
const SMOOTHED_OVER_STEPS: usize = 5;
const STRESS_STANDS_ALONE_FOR_STEPS: usize = 30;
const QUIETEST_STRESS: f32 = 0.6;
const QUIETEST_VOICE: f32 = 0.1;

/// How loud the voice is through a line, relative to its louder moments.
pub(crate) struct Loudness {
    by_step: Vec<f32>,
}

/// An unbroken stretch of voice.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct VoicedStretch {
    pub seconds: Range<f32>,
    pub loudest: f32,
}

/// A moment the speaker leans on.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Stress {
    pub time: f32,
    pub strength: f32,
}

impl Loudness {
    pub fn of(speech: &Speech) -> Self {
        let samples_per_step = (SAMPLE_RATE as f32 * STEP_SECONDS) as usize;
        let rough: Vec<f32> = speech
            .samples()
            .chunks(samples_per_step)
            .map(|step| {
                (step.iter().map(|sample| sample * sample).sum::<f32>() / step.len() as f32).sqrt()
            })
            .collect();
        let smoothed: Vec<f32> = (0..rough.len())
            .map(|step| {
                let nearby = &rough[step.saturating_sub(SMOOTHED_OVER_STEPS / 2)
                    ..(step + SMOOTHED_OVER_STEPS / 2 + 1).min(rough.len())];
                nearby.iter().sum::<f32>() / nearby.len() as f32
            })
            .collect();
        let loud = louder_moments(&smoothed);
        Self {
            by_step: smoothed.iter().map(|level| level / loud).collect(),
        }
    }

    pub fn voice_starts(&self) -> Option<f32> {
        self.by_step
            .iter()
            .position(|level| *level > QUIETEST_VOICE)
            .map(time_of_step)
    }

    pub fn voice_ends(&self) -> Option<f32> {
        self.by_step
            .iter()
            .rposition(|level| *level > QUIETEST_VOICE)
            .map(time_of_step)
    }

    /// Leaves out bursts too short to be voice.
    pub fn voiced_stretches(&self) -> Vec<VoicedStretch> {
        let voiced_by_step: Vec<bool> = self
            .by_step
            .iter()
            .map(|level| *level > QUIETEST_VOICE)
            .collect();
        let mut steps_before = 0;
        voiced_by_step
            .chunk_by(|step, next| step == next)
            .filter_map(|run| {
                let steps = steps_before..steps_before + run.len();
                steps_before = steps.end;
                (run[0] && run.len() >= SHORTEST_VOICED_STRETCH_STEPS).then(|| VoicedStretch {
                    seconds: steps.start as f32 * STEP_SECONDS..steps.end as f32 * STEP_SECONDS,
                    loudest: self.by_step[steps].iter().copied().fold(0.0, f32::max),
                })
            })
            .collect()
    }

    pub fn stresses(&self) -> Vec<Stress> {
        (0..self.by_step.len())
            .filter(|step| {
                let level = self.by_step[*step];
                let around = &self.by_step[step.saturating_sub(STRESS_STANDS_ALONE_FOR_STEPS)
                    ..(step + STRESS_STANDS_ALONE_FOR_STEPS + 1).min(self.by_step.len())];
                level >= QUIETEST_STRESS && around.iter().all(|other| *other <= level)
            })
            .map(|step| Stress {
                time: time_of_step(step),
                strength: self.by_step[step].min(1.5),
            })
            .collect()
    }
}

fn time_of_step(step: usize) -> f32 {
    (step as f32 + 0.5) * STEP_SECONDS
}

fn louder_moments(levels: &[f32]) -> f32 {
    let mut ordered = levels.to_vec();
    ordered.sort_by(f32::total_cmp);
    let ninth_decile = ordered.get(ordered.len() * 9 / 10).copied().unwrap_or(0.0);
    ninth_decile.max(f32::MIN_POSITIVE)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_helper::{silence, speech_with_bursts};

    #[test]
    fn the_voice_starts_and_ends_with_the_sound() {
        let loudness = Loudness::of(&speech_with_bursts(&[(0.5, 1.0, 0.5)], 2.0));
        assert!((loudness.voice_starts().unwrap() - 0.52).abs() < 0.05);
        assert!((loudness.voice_ends().unwrap() - 0.98).abs() < 0.05);
    }

    #[test]
    fn each_swell_of_the_voice_is_one_stress_at_its_loudest() {
        let loudness = Loudness::of(&speech_with_bursts(
            &[(0.2, 0.6, 0.5), (1.0, 1.4, 0.4), (2.0, 2.4, 0.05)],
            3.0,
        ));
        let stresses = loudness.stresses();
        assert_eq!(stresses.len(), 2);
        assert!((stresses[0].time - 0.4).abs() < 0.03);
        assert!((stresses[1].time - 1.2).abs() < 0.03);
        assert!(stresses[0].strength > stresses[1].strength);
    }

    #[test]
    fn each_swell_of_the_voice_is_one_voiced_stretch() {
        let loudness = Loudness::of(&speech_with_bursts(
            &[(0.2, 0.6, 0.5), (1.0, 1.4, 0.4)],
            2.0,
        ));
        let stretches = loudness.voiced_stretches();
        assert_eq!(stretches.len(), 2);
        assert!((stretches[0].seconds.start - 0.22).abs() < 0.05);
        assert!((stretches[0].seconds.end - 0.58).abs() < 0.05);
        assert!((stretches[1].seconds.start - 1.02).abs() < 0.05);
        assert!(stretches[0].loudest > stretches[1].loudest);
    }

    #[test]
    fn a_click_is_not_a_voiced_stretch() {
        let loudness = Loudness::of(&speech_with_bursts(
            &[(0.2, 0.6, 0.5), (1.0, 1.02, 0.5)],
            2.0,
        ));
        assert_eq!(loudness.voiced_stretches().len(), 1);
    }

    #[test]
    fn silence_has_no_voice_and_no_stress() {
        let loudness = Loudness::of(&silence(1.0));
        assert_eq!(loudness.voice_starts(), None);
        assert!(loudness.voiced_stretches().is_empty());
        assert!(loudness.stresses().is_empty());
    }
}
