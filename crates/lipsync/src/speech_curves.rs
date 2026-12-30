use fxarchive::{AnimCurve, GAME_FRAME_RATE};

use crate::keys::curve_through;
use crate::loudness::{Loudness, VoicedStretch};
use crate::mouth_shape::{MouthShape, Pose};
use crate::phoneme_track::PhonemeTrack;
use crate::speech::Speech;
use crate::speech_target::SpeechTarget;

const MOUTH_LEADS_SOUND_BY: f32 = 0.017;
const PULL_OF_A_SOUND_FADES_OVER: f32 = 0.04;
/// A pull that came to a point would put a corner in every curve at every sound, and a key
/// with it.
const PULL_OF_A_SOUND_PEAKS_OVER: f32 = 0.035;
const PULL_OF_A_SOUND_REACHES: f32 = 0.5;
const PULL_OF_REST: f32 = 0.074;
const SMALLEST_VISIBLE_WEIGHT: f32 = 1.0 / 255.0;
const SILENCE_PULLS_EVERY: f32 = 0.05;
const SILENCE_LEAVES_EACH_END_OF_A_PAUSE_FREE_FOR: f32 = 0.05;
const VOICE_CARRIES_A_SOUND_ONCE_NONE_IS_WITHIN: f32 = 0.15;
const CARRIED_SOUND_PULLS_EVERY: f32 = 0.1;
const QUIETEST_VOICE_KEEPS_THIS_MUCH_OF_A_CARRIED_SOUND: f32 = 0.5;
const WORDLESS_SOUND_IS_THIS_FAR_FROM_ANY_OTHER: f32 = 0.25;
const QUIETEST_WORDLESS_SOUND: f32 = 0.6;

#[derive(Clone, Copy)]
struct Sound {
    time: f32,
    shape: MouthShape,
}

/// A curve for each speech target the voice moves. Every sound pulls each target towards its
/// own shape, hardest at its own moment and as hard as that sound needs that target. So a
/// closure cuts through the surrounding vowels, a tongue sound rides on them, and a pause shuts
/// the mouth.
pub fn speech_curves(
    speech: &Speech,
    phonemes: &PhonemeTrack,
    articulation: f32,
) -> Vec<AnimCurve> {
    let loudness = Loudness::of(speech);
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
    let mut sounds = sounds_carried(&heard, &loudness);
    sounds.extend(heard);
    let earliest = sounds.iter().map(|sound| sound.time).reduce(f32::min);
    let latest = sounds.iter().map(|sound| sound.time).reduce(f32::max);
    let (Some(earliest), Some(latest)) = (earliest, latest) else {
        return Vec::new();
    };
    sounds.extend(silences(&loudness));
    sounds.sort_by(|sound, other| sound.time.total_cmp(&other.time));

    let first_frame = ((earliest - PULL_OF_A_SOUND_REACHES) * GAME_FRAME_RATE).floor() as i32;
    let last_frame = ((latest + PULL_OF_A_SOUND_REACHES) * GAME_FRAME_RATE).ceil() as i32;
    let pose_by_frame: Vec<Pose> = (first_frame..=last_frame)
        .map(|frame| {
            let at_rest = frame == first_frame || frame == last_frame;
            if at_rest {
                Pose::default()
            } else {
                pose_at(&sounds, frame as f32 / GAME_FRAME_RATE)
            }
        })
        .collect();

    SpeechTarget::ALL
        .into_iter()
        .filter_map(|target| {
            let weights: Vec<f32> = pose_by_frame
                .iter()
                .map(|pose| pose.weight(target) * articulation)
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
/// keeps the shape of the nearest sound in the same stretch of voice, with more of it the louder
/// the voice stays. A stretch with no sound in it at all opens the mouth if it is loud enough
/// to be more than a breath.
fn sounds_carried(heard: &[Sound], loudness: &Loudness) -> Vec<Sound> {
    let mut carried = Vec::new();
    for VoicedStretch { seconds, loudest } in loudness.voiced_stretches() {
        let length = seconds.end - seconds.start;
        let pulls = (length / CARRIED_SOUND_PULLS_EVERY).round().max(1.0);
        for pull in 0..pulls as usize {
            let voiced_at = seconds.start + (pull as f32 + 0.5) * length / pulls;
            let time = voiced_at - MOUTH_LEADS_SOUND_BY;
            let nearest = nearest_sound(heard, time);
            let apart = nearest.map_or(f32::INFINITY, |sound| (sound.time - time).abs());
            let shape = if apart < VOICE_CARRIES_A_SOUND_ONCE_NONE_IS_WITHIN {
                continue;
            } else if let Some(sound) = nearest.filter(|sound| seconds.contains(&sound.time)) {
                let kept =
                    QUIETEST_VOICE_KEEPS_THIS_MUCH_OF_A_CARRIED_SOUND + loudness.at(voiced_at);
                sound.shape.relaxed_to(kept.min(1.0))
            } else if apart > WORDLESS_SOUND_IS_THIS_FAR_FROM_ANY_OTHER
                && loudest >= QUIETEST_WORDLESS_SOUND
            {
                MouthShape::wordless()
            } else {
                continue;
            };
            carried.push(Sound { time, shape });
        }
    }
    carried
}

/// A pause is a sound too, and it shuts the mouth. Its ends are left to the sounds
/// on either side, which the mouth is still leaving or already forming.
fn silences(loudness: &Loudness) -> Vec<Sound> {
    loudness
        .quiet_stretches()
        .into_iter()
        .flat_map(|quiet| {
            let from = quiet.start + SILENCE_LEAVES_EACH_END_OF_A_PAUSE_FREE_FOR;
            let until = quiet.end - SILENCE_LEAVES_EACH_END_OF_A_PAUSE_FREE_FOR;
            let pulls = if until < from {
                0
            } else {
                ((until - from) / SILENCE_PULLS_EVERY) as usize + 1
            };
            (0..pulls).map(move |pull| Sound {
                time: from + pull as f32 * SILENCE_PULLS_EVERY,
                shape: MouthShape::silence(),
            })
        })
        .collect()
}

fn nearest_sound(sounds: &[Sound], time: f32) -> Option<&Sound> {
    sounds.iter().min_by(|sound, other| {
        (sound.time - time)
            .abs()
            .total_cmp(&(other.time - time).abs())
    })
}

fn pose_at(sounds: &[Sound], time: f32) -> Pose {
    let within_reach = sounds.partition_point(|sound| sound.time < time - PULL_OF_A_SOUND_REACHES)
        ..sounds.partition_point(|sound| sound.time <= time + PULL_OF_A_SOUND_REACHES);
    let pulls = sounds[within_reach].iter().map(|sound| {
        let apart =
            (time - sound.time).hypot(PULL_OF_A_SOUND_PEAKS_OVER) - PULL_OF_A_SOUND_PEAKS_OVER;
        (sound.shape, (-apart / PULL_OF_A_SOUND_FADES_OVER).exp())
    });
    Pose::settled_between(pulls, PULL_OF_REST)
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

    fn spoken_from(start: f32, until: f32) -> Speech {
        speech_with_bursts(&[(start, until, 0.5)], until + 0.5)
    }

    fn value_of(curves: &[AnimCurve], name: &str, time: f32) -> f32 {
        curves
            .iter()
            .find(|curve| curve.name == name)
            .map_or(0.0, |curve| curve.value_at(time))
    }

    #[test]
    fn the_lips_close_for_m_and_open_for_the_vowel_after_it() {
        let phonemes = track(&[("m", 0.5), ("ɑː", 0.7)]);
        let curves = speech_curves(&spoken_from(0.4, 0.9), &phonemes, 1.0);
        let lips_closed = anim_curve_named(&curves, "PBM");
        let open = anim_curve_named(&curves, "open");

        assert!(lips_closed.value_at(0.48) > 0.5);
        assert!(lips_closed.value_at(0.68) < 0.05);
        assert!(open.value_at(0.48) < 0.05);
        assert!(open.value_at(0.68) > 0.3);
    }

    #[test]
    fn the_mouth_is_at_rest_before_and_after_speech() {
        let phonemes = track(&[("m", 0.5), ("ɑː", 0.7)]);
        let curves = speech_curves(&spoken_from(0.4, 0.9), &phonemes, 1.0);
        for curve in &curves {
            assert_eq!(curve.keys.first().unwrap().value, 0.0, "{}", curve.name);
            assert_eq!(curve.keys.last().unwrap().value, 0.0, "{}", curve.name);
            assert!(curve.keys.first().unwrap().time < 0.3);
            assert!(curve.keys.last().unwrap().time > 0.9);
            assert!(
                curve.keys.len() < 16,
                "{} has {} keys",
                curve.name,
                curve.keys.len()
            );
        }
    }

    #[test]
    fn the_mouth_starts_to_open_before_the_first_sound() {
        let curves = speech_curves(&spoken_from(0.95, 1.3), &track(&[("ɑː", 1.0)]), 1.0);
        let open = anim_curve_named(&curves, "open");
        let fully = open.value_at(1.0);

        assert_eq!(open.value_at(0.5), 0.0);
        assert!(open.value_at(0.85) > fully * 0.25);
        assert!(open.value_at(0.85) < fully * 0.9);
    }

    #[test]
    fn a_pause_shuts_the_mouth_but_it_stays_open_between_close_sounds() {
        let open_halfway_through = |gap: f32| {
            let phonemes = track(&[("ɑː", 1.0), ("ɑː", 1.0 + gap)]);
            let curves = speech_curves(&silence(3.0), &phonemes, 1.0);
            anim_curve_named(&curves, "open").value_at(1.0 + gap / 2.0)
        };
        assert!(open_halfway_through(1.0) < 0.01);
        assert!(open_halfway_through(0.4) < 0.1);
        assert!(open_halfway_through(0.1) > 0.3);
    }

    #[test]
    fn closing_the_lips_cuts_through_the_vowels_around_it_and_a_tongue_sound_does_not() {
        let open_at_the_consonant = |consonant: &str| {
            let phonemes = track(&[("ɑː", 0.9), (consonant, 1.0), ("ɑː", 1.1)]);
            let curves = speech_curves(&spoken_from(0.8, 1.2), &phonemes, 1.0);
            anim_curve_named(&curves, "open").value_at(1.0 - MOUTH_LEADS_SOUND_BY)
        };
        assert!(open_at_the_consonant("m") < 0.1);
        assert!(open_at_the_consonant("k") > 0.3);
    }

    #[test]
    fn the_throat_and_nostrils_move_with_open_vowels() {
        let curves = speech_curves(&spoken_from(0.4, 0.7), &track(&[("ɑː", 0.5)]), 1.0);
        assert!(value_of(&curves, "Adams_Apple", 0.5) > 0.15);
        assert!(value_of(&curves, "Nostril_Dilate", 0.5) > 0.15);
    }

    #[test]
    fn targets_no_sound_uses_get_no_curve() {
        let curves = speech_curves(&spoken_from(0.4, 0.7), &track(&[("ɑː", 0.5)]), 1.0);
        assert!(curves.iter().all(|curve| curve.name != "PBM"));
        assert!(speech_curves(&silence(1.0), &track(&[("<unk>", 0.5)]), 1.0).is_empty());
    }

    #[test]
    fn articulation_scales_how_far_the_mouth_moves() {
        let phonemes = track(&[("ɑː", 0.5)]);
        let open_with = |articulation: f32| {
            let curves = speech_curves(&spoken_from(0.4, 0.7), &phonemes, articulation);
            value_of(&curves, "open", 0.5)
        };
        assert!((open_with(0.5) - open_with(1.0) / 2.0).abs() < 0.02);
        assert!(open_with(5.0) <= 1.0);
    }

    #[test]
    fn the_mouth_holds_a_vowel_for_as_long_as_the_voice_carries_it() {
        let held = speech_with_bursts(&[(0.4, 2.0, 0.5)], 2.5);
        let phonemes = track(&[("n", 0.5), ("oʊ", 0.6)]);
        let rounded_late_in_the_line =
            |speech: &Speech| value_of(&speech_curves(speech, &phonemes, 1.0), "W", 1.5);

        assert!(rounded_late_in_the_line(&held) > 0.3);
        assert_eq!(rounded_late_in_the_line(&silence(2.5)), 0.0);
    }

    #[test]
    fn a_carried_sound_fades_with_the_voice() {
        let fading = speech_with_bursts(&[(0.4, 2.4, 0.5)], 3.0);
        let curves = speech_curves(&fading, &track(&[("oʊ", 1.4)]), 1.0);
        let rounded = anim_curve_named(&curves, "W");

        assert!(rounded.value_at(2.25) > 0.1);
        assert!(rounded.value_at(2.25) < rounded.value_at(1.8) * 0.8);
    }

    #[test]
    fn the_mouth_opens_for_a_sound_with_no_words_in_it() {
        let grunt = speech_with_bursts(&[(0.3, 0.6, 0.5)], 1.0);
        let curves = speech_curves(&grunt, &track(&[]), 1.0);
        let open = anim_curve_named(&curves, "open");

        assert!((open.value_at(0.45) - 0.35).abs() < 0.05);
        assert_eq!(open.value_at(0.0), 0.0);
        assert_eq!(open.value_at(1.0), 0.0);
        assert!(anim_curve_named(&curves, "wide").value_at(0.45) > 0.3);
    }

    #[test]
    fn sounds_heard_are_not_carried_as_well() {
        let spoken = Loudness::of(&speech_with_bursts(&[(0.3, 0.8, 0.5)], 1.2));
        let heard: Vec<Sound> = [0.4, 0.55, 0.7]
            .into_iter()
            .map(|time| Sound {
                time,
                shape: MouthShape::of_phoneme("m").unwrap(),
            })
            .collect();

        assert!(sounds_carried(&heard, &spoken).is_empty());
        assert!(!sounds_carried(&heard[..1], &spoken).is_empty());
    }

    #[test]
    fn silence_pulls_only_well_inside_a_pause() {
        let two_words = Loudness::of(&speech_with_bursts(
            &[(0.0, 0.5, 0.5), (1.0, 1.5, 0.5)],
            1.5,
        ));
        let pulls = silences(&two_words);
        assert!(pulls.len() >= 6, "{} pulls", pulls.len());
        assert!(pulls.iter().all(|pull| (0.52..0.98).contains(&pull.time)));
    }
}
