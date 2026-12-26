use crate::recognizer::PhonemeScores;

#[derive(Clone, Debug, PartialEq)]
pub struct TimedPhoneme {
    pub phoneme: String,
    /// When the phoneme is at its clearest.
    pub peak_time: f32,
    pub confidence: f32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct PhonemeTrack {
    pub phonemes: Vec<TimedPhoneme>,
}

impl PhonemeTrack {
    /// The likeliest phoneme of every frame, with repeats and the gaps between phonemes dropped.
    pub fn most_likely(scores: &PhonemeScores) -> Self {
        let mut phonemes: Vec<TimedPhoneme> = Vec::new();
        let mut run: Option<Run> = None;
        for frame in 0..scores.frame_count() {
            let (token, log_probability) = likeliest(scores.frame(frame));
            match &mut run {
                Some(current) if current.token == token => current.include(frame, log_probability),
                _ => {
                    phonemes.extend(run.take().and_then(|finished| finished.phoneme(scores)));
                    run = Some(Run::starting(token, frame, log_probability));
                }
            }
        }
        phonemes.extend(run.and_then(|finished| finished.phoneme(scores)));
        Self { phonemes }
    }
}

struct Run {
    token: usize,
    clearest_frame: usize,
    highest_log_probability: f32,
}

impl Run {
    fn starting(token: usize, frame: usize, log_probability: f32) -> Self {
        Self {
            token,
            clearest_frame: frame,
            highest_log_probability: log_probability,
        }
    }

    fn include(&mut self, frame: usize, log_probability: f32) {
        if log_probability > self.highest_log_probability {
            self.clearest_frame = frame;
            self.highest_log_probability = log_probability;
        }
    }

    fn phoneme(self, scores: &PhonemeScores) -> Option<TimedPhoneme> {
        (self.token != scores.blank).then(|| TimedPhoneme {
            phoneme: scores.phonemes[self.token].clone(),
            peak_time: PhonemeScores::time_of_frame(self.clearest_frame as f32),
            confidence: self.highest_log_probability.exp(),
        })
    }
}

fn likeliest(frame: &[f32]) -> (usize, f32) {
    frame
        .iter()
        .copied()
        .enumerate()
        .max_by(|(_, a), (_, b)| a.total_cmp(b))
        .expect("frames hold a score for every phoneme")
}

#[cfg(test)]
mod tests {
    use super::*;

    const BLANK: usize = 0;

    fn scores(tokens_by_frame: &[usize]) -> PhonemeScores {
        let phonemes: Vec<String> = ["<pad>", "h", "aɪ"].map(str::to_owned).to_vec();
        let log_probabilities = tokens_by_frame
            .iter()
            .flat_map(|likeliest| {
                (0..phonemes.len()).map(move |token| if token == *likeliest { -0.1 } else { -5.0 })
            })
            .collect();
        PhonemeScores {
            phonemes,
            blank: BLANK,
            frame_count: tokens_by_frame.len(),
            log_probabilities,
        }
    }

    #[test]
    fn repeats_and_gaps_collapse_into_single_phonemes() {
        let track = PhonemeTrack::most_likely(&scores(&[BLANK, 1, 1, BLANK, 2, 2, 2, BLANK]));
        let heard: Vec<&str> = track
            .phonemes
            .iter()
            .map(|timed| timed.phoneme.as_str())
            .collect();

        assert_eq!(heard, ["h", "aɪ"]);
    }

    #[test]
    fn a_phoneme_repeated_across_a_gap_is_heard_twice() {
        let track = PhonemeTrack::most_likely(&scores(&[1, BLANK, 1]));
        assert_eq!(track.phonemes.len(), 2);
    }

    #[test]
    fn phonemes_are_timed_by_the_frame_they_fall_in() {
        let track = PhonemeTrack::most_likely(&scores(&[BLANK, BLANK, 1]));
        assert!((track.phonemes[0].peak_time - 0.0525).abs() < 1e-6);
    }
}
