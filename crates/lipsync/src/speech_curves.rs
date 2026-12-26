use fxarchive::{AnimCurve, GAME_FRAME_RATE};

use crate::keys::curve_through;
use crate::loudness::{Loudness, VoicedStretch};
use crate::mouth_shape::MouthShape;
use crate::phoneme_track::PhonemeTrack;
use crate::speech::Speech;
use crate::speech_target::SpeechTarget;

const MOUTH_LEADS_SOUND_BY: f32 = 0.017;
const PULL_OF_A_SOUND_SPREADS_OVER: f32 = 0.07;
const PULL_OF_A_SOUND_REACHES: f32 = 0.25;
const PULL_OF_REST: f32 = 0.2;
const SMALLEST_VISIBLE_WEIGHT: f32 = 1.0 / 255.0;
/// Sounds heard a little early or late blur into their neighbours. This gives the mouth back the
/// range it has in the game's own lines.
const RANGE_LOST_TO_BLENDING: f32 = 1.2;
const VOICE_CARRIES_A_SOUND_ONCE_NONE_IS_WITHIN: f32 = 0.15;
const CARRIED_SOUND_PULLS_EVERY: f32 = 0.1;
const MOUTH_RELAXES_WHILE_CARRYING_TO: f32 = 0.4;
const QUIETEST_WORDLESS_SOUND: f32 = 0.6;

#[derive(Clone, Copy)]
struct Sound {
    time: f32,
    shape: MouthShape,
}

/// A curve for each speech target the voice moves. Every sound pulls the mouth towards its
/// shape, hardest at its own moment, so neighbouring sounds blend into each other.
pub fn speech_curves(
    speech: &Speech,
    phonemes: &PhonemeTrack,
    articulation: f32,
) -> Vec<AnimCurve> {
    let heard: Vec<Sound> = phonemes
        .phonemes
        .iter()
        .filter_map(|timed| {
            Some(Sound {
                time: timed.peak_time - MOUTH_LEADS_SOUND_BY,
                shape: MouthShape::of_phoneme(&timed.phoneme)?,
            })
        })
        .collect();
    let mut sounds = sounds_carried(&heard, &Loudness::of(speech).voiced_stretches());
    sounds.extend(heard);
    sounds.sort_by(|sound, other| sound.time.total_cmp(&other.time));

    let (Some(first), Some(last)) = (sounds.first(), sounds.last()) else {
        return Vec::new();
    };
    let first_frame = ((first.time - PULL_OF_A_SOUND_REACHES) * GAME_FRAME_RATE).floor() as i32;
    let last_frame = ((last.time + PULL_OF_A_SOUND_REACHES) * GAME_FRAME_RATE).ceil() as i32;
    let mouth_by_frame: Vec<MouthShape> = (first_frame..=last_frame)
        .map(|frame| {
            let at_rest = frame == first_frame || frame == last_frame;
            if at_rest {
                MouthShape::default()
            } else {
                mouth_at(&sounds, frame as f32 / GAME_FRAME_RATE)
            }
        })
        .collect();

    SpeechTarget::ALL
        .into_iter()
        .filter_map(|target| {
            let weights: Vec<f32> = mouth_by_frame
                .iter()
                .map(|mouth| mouth.weight(target) * RANGE_LOST_TO_BLENDING * articulation)
                .map(|weight| {
                    if weight < SMALLEST_VISIBLE_WEIGHT {
                        0.0
                    } else {
                        weight.min(1.0)
                    }
                })
                .collect();
            weights
                .iter()
                .any(|weight| *weight > 0.0)
                .then(|| curve_through(target.curve_name(), &weights, first_frame))
        })
        .collect()
}

/// A held vowel, a grunt or a scream goes on with no new sound to hear. Through it the mouth
/// keeps some of the shape of the nearest sound in the same stretch of voice. A stretch with no
/// sound in it at all opens the mouth if it is loud enough to be more than a breath.
fn sounds_carried(heard: &[Sound], voiced_stretches: &[VoicedStretch]) -> Vec<Sound> {
    let mut carried = Vec::new();
    for stretch in voiced_stretches {
        let VoicedStretch { seconds, loudest } = stretch;
        let length = seconds.end - seconds.start;
        let pulls = (length / CARRIED_SOUND_PULLS_EVERY).round().max(1.0);
        for pull in 0..pulls as usize {
            let time = seconds.start + (pull as f32 + 0.5) * length / pulls - MOUTH_LEADS_SOUND_BY;
            let nearest = nearest_sound(heard, time);
            let apart = nearest.map_or(f32::INFINITY, |sound| (sound.time - time).abs());
            let shape = if apart < VOICE_CARRIES_A_SOUND_ONCE_NONE_IS_WITHIN {
                continue;
            } else if let Some(sound) = nearest.filter(|sound| seconds.contains(&sound.time)) {
                sound.shape.relaxed_to(MOUTH_RELAXES_WHILE_CARRYING_TO)
            } else if apart > PULL_OF_A_SOUND_REACHES && *loudest >= QUIETEST_WORDLESS_SOUND {
                MouthShape::wordless()
            } else {
                continue;
            };
            carried.push(Sound { time, shape });
        }
    }
    carried
}

fn nearest_sound(sounds: &[Sound], time: f32) -> Option<&Sound> {
    let later = sounds.partition_point(|sound| sound.time < time);
    sounds[later.saturating_sub(1)..(later + 1).min(sounds.len())]
        .iter()
        .min_by(|sound, other| {
            (sound.time - time)
                .abs()
                .total_cmp(&(other.time - time).abs())
        })
}

fn mouth_at(sounds: &[Sound], time: f32) -> MouthShape {
    let within_reach = sounds.partition_point(|sound| sound.time < time - PULL_OF_A_SOUND_REACHES)
        ..sounds.partition_point(|sound| sound.time <= time + PULL_OF_A_SOUND_REACHES);
    let pulls = sounds[within_reach].iter().map(|sound| {
        let spreads_away = (time - sound.time) / PULL_OF_A_SOUND_SPREADS_OVER;
        (sound.shape, (-0.5 * spreads_away * spreads_away).exp())
    });
    MouthShape::pulled_between(pulls, PULL_OF_REST)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::phoneme_track::TimedPhoneme;
    use crate::test_helper::{anim_curve_named, silence, speech_with_bursts};

    fn track(phonemes: &[(&str, f32)]) -> PhonemeTrack {
        PhonemeTrack {
            phonemes: phonemes
                .iter()
                .map(|(phoneme, peak_time)| TimedPhoneme {
                    phoneme: (*phoneme).to_owned(),
                    peak_time: *peak_time,
                    confidence: 1.0,
                })
                .collect(),
        }
    }

    #[test]
    fn the_lips_close_for_m_and_open_for_the_vowel_after_it() {
        let curves = speech_curves(&silence(1.0), &track(&[("m", 0.5), ("ɑː", 0.7)]), 1.0);
        let lips_closed = anim_curve_named(&curves, "PBM");
        let open = anim_curve_named(&curves, "open");

        assert!(lips_closed.value_at(0.48) > 0.5);
        assert!(lips_closed.value_at(0.68) < 0.05);
        assert!(open.value_at(0.48) < 0.05);
        assert!(open.value_at(0.68) > 0.3);
    }

    #[test]
    fn the_mouth_is_at_rest_before_and_after_speech() {
        let curves = speech_curves(&silence(1.0), &track(&[("m", 0.5), ("ɑː", 0.7)]), 1.0);
        for curve in &curves {
            assert_eq!(curve.keys.first().unwrap().value, 0.0, "{}", curve.name);
            assert_eq!(curve.keys.last().unwrap().value, 0.0, "{}", curve.name);
            assert!(curve.keys.first().unwrap().time < 0.3);
            assert!(curve.keys.last().unwrap().time > 0.9);
            assert!(
                curve.keys.len() < 12,
                "{} has {} keys",
                curve.name,
                curve.keys.len()
            );
        }
    }

    #[test]
    fn the_mouth_rests_through_a_pause_but_stays_open_between_close_sounds() {
        let open_halfway_through = |pause: f32| {
            let phonemes = track(&[("ɑː", 1.0), ("ɑː", 1.0 + pause)]);
            let curves = speech_curves(&silence(3.0), &phonemes, 1.0);
            anim_curve_named(&curves, "open").value_at(1.0 + pause / 2.0)
        };
        assert!(open_halfway_through(1.0) < 0.01);
        assert!(open_halfway_through(0.1) > 0.3);
    }

    #[test]
    fn a_sound_between_two_others_is_softened_by_them() {
        let lips_closed_at_most = |phonemes: &[(&str, f32)]| {
            anim_curve_named(&speech_curves(&silence(2.0), &track(phonemes), 1.0), "PBM")
                .keys
                .iter()
                .map(|key| key.value)
                .fold(0.0, f32::max)
        };
        let alone = lips_closed_at_most(&[("m", 1.0)]);
        let crowded = lips_closed_at_most(&[("ɑː", 0.95), ("m", 1.0), ("ɑː", 1.05)]);
        assert!(alone > 0.6);
        assert!(crowded < alone * 0.75, "{crowded} against {alone}");
    }

    #[test]
    fn targets_no_sound_uses_get_no_curve() {
        let curves = speech_curves(&silence(1.0), &track(&[("ɑː", 0.5)]), 1.0);
        assert!(curves.iter().all(|curve| curve.name != "PBM"));
        assert!(speech_curves(&silence(1.0), &track(&[("<unk>", 0.5)]), 1.0).is_empty());
    }

    #[test]
    fn the_mouth_holds_a_vowel_for_as_long_as_the_voice_carries_it() {
        let held = speech_with_bursts(&[(0.4, 2.0, 0.5)], 2.5);
        let phonemes = track(&[("n", 0.5), ("oʊ", 0.6)]);
        let rounded_late_in_the_line = |speech: &Speech| {
            anim_curve_named(&speech_curves(speech, &phonemes, 1.0), "W").value_at(1.5)
        };

        assert!(rounded_late_in_the_line(&held) > 0.15);
        assert_eq!(rounded_late_in_the_line(&silence(2.5)), 0.0);
    }

    #[test]
    fn the_mouth_opens_for_a_sound_with_no_words_in_it() {
        let grunt = speech_with_bursts(&[(0.3, 0.6, 0.5)], 1.0);
        let curves = speech_curves(&grunt, &track(&[]), 1.0);
        let open = anim_curve_named(&curves, "open");

        assert!((open.value_at(0.45) - 0.5).abs() < 0.1);
        assert_eq!(open.value_at(0.0), 0.0);
        assert_eq!(open.value_at(1.0), 0.0);
        assert!(anim_curve_named(&curves, "wide").value_at(0.45) > 0.45);
    }

    #[test]
    fn sounds_heard_are_not_carried_twice() {
        let spoken = speech_with_bursts(&[(0.3, 0.8, 0.5)], 1.2);
        let phonemes = track(&[("m", 0.4), ("ɑː", 0.55), ("m", 0.7)]);
        let lips_closed_in = |speech: &Speech| {
            let curves = speech_curves(speech, &phonemes, 1.0);
            anim_curve_named(&curves, "PBM").clone()
        };

        assert_eq!(lips_closed_in(&spoken), lips_closed_in(&silence(1.2)));
    }
}
