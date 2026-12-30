use std::ops::Range;

use crate::speech::{SAMPLE_RATE, Speech};

const STEP_SECONDS: f32 = 0.01;
const SHORTEST_STRETCH_STEPS: usize = 8;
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

#[derive(Clone, Copy, PartialEq)]
enum Stretch {
    Voiced,
    Quiet,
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

    pub fn at(&self, seconds: f32) -> f32 {
        if seconds < 0.0 {
            return 0.0;
        }
        let step = (seconds / STEP_SECONDS) as usize;
        self.by_step.get(step).copied().unwrap_or(0.0)
    }

    /// Leaves out bursts too short to be voice.
    pub fn voiced_stretches(&self) -> Vec<VoicedStretch> {
        self.stretches_that_are(Stretch::Voiced)
            .into_iter()
            .map(|steps| VoicedStretch {
                seconds: seconds_of(&steps),
                loudest: self.by_step[steps].iter().copied().fold(0.0, f32::max),
            })
            .collect()
    }

    /// Leaves out gaps too short to be a pause, such as the one a `t` makes.
    pub fn quiet_stretches(&self) -> Vec<Range<f32>> {
        self.stretches_that_are(Stretch::Quiet)
            .iter()
            .map(seconds_of)
            .collect()
    }

    fn stretches_that_are(&self, wanted: Stretch) -> Vec<Range<usize>> {
        let stretch_by_step: Vec<Stretch> = self
            .by_step
            .iter()
            .map(|level| {
                if *level > QUIETEST_VOICE {
                    Stretch::Voiced
                } else {
                    Stretch::Quiet
                }
            })
            .collect();
        let mut steps_before = 0;
        stretch_by_step
            .chunk_by(|step, next| step == next)
            .filter_map(|run| {
                let steps = steps_before..steps_before + run.len();
                steps_before = steps.end;
                (run[0] == wanted && run.len() >= SHORTEST_STRETCH_STEPS).then_some(steps)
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

fn seconds_of(steps: &Range<usize>) -> Range<f32> {
    steps.start as f32 * STEP_SECONDS..steps.end as f32 * STEP_SECONDS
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
    fn the_gaps_between_swells_are_quiet_stretches() {
        let loudness = Loudness::of(&speech_with_bursts(
            &[(0.2, 0.6, 0.5), (1.0, 1.4, 0.4)],
            2.0,
        ));
        let quiet = loudness.quiet_stretches();
        assert_eq!(quiet.len(), 3);
        assert_eq!(quiet[0].start, 0.0);
        assert!((quiet[1].start - 0.58).abs() < 0.05);
        assert!((quiet[1].end - 1.02).abs() < 0.05);
        assert!((quiet[2].end - 2.0).abs() < 0.02);
    }

    #[test]
    fn a_gap_as_short_as_a_stop_is_not_a_quiet_stretch() {
        let loudness = Loudness::of(&speech_with_bursts(
            &[(0.2, 0.6, 0.5), (0.63, 1.0, 0.5)],
            1.0,
        ));
        assert!(
            loudness
                .quiet_stretches()
                .iter()
                .all(|quiet| quiet.end < 0.3)
        );
    }

    #[test]
    fn loudness_can_be_read_at_any_moment() {
        let loudness = Loudness::of(&speech_with_bursts(&[(0.2, 0.6, 0.5)], 1.0));
        assert!(loudness.at(0.4) > 0.9);
        assert_eq!(loudness.at(0.9), 0.0);
        assert_eq!(loudness.at(-1.0), 0.0);
        assert_eq!(loudness.at(5.0), 0.0);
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
