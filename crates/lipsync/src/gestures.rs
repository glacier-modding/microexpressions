use fxarchive::{AnimCurve, AnimKey};

use crate::dice::Dice;
use crate::keys::curve;
use crate::loudness::{Loudness, Stress};
use crate::performance::PerformanceOptions;
use crate::speech::Speech;

const DIALOGUE_SETTLES_IN: f32 = 0.5;
const EYES_DART_IN: f32 = 0.07;
const EYES_RETURN_IN: f32 = 0.3;
const EYELIDS_CLOSE_IN: f32 = 0.13;
const EYELIDS_OPEN_IN: f32 = 0.12;
const BLINK_JOINS_A_GLANCE_WITHIN: f32 = 0.4;
const SHORTEST_WAIT_BETWEEN_BROW_RAISES: f32 = 1.0;

struct Voice {
    starts: f32,
    ends: f32,
    stresses: Vec<Stress>,
}

struct Glance {
    leaves_at: f32,
    returns_at: f32,
    pitch: f32,
    yaw: f32,
}

struct BrowRaise {
    time: f32,
    left: f32,
    right: f32,
    held_for: f32,
}

/// The curve every spoken line of the game carries while its audio plays.
pub fn dialogue_curve(speech_seconds: f32) -> AnimCurve {
    let settled_until = speech_seconds.max(DIALOGUE_SETTLES_IN);
    curve(
        "Dialogue",
        vec![
            AnimKey::flat(0.0, 0.0),
            AnimKey {
                time: 4.0 / 60.0,
                value: 0.58,
                slope_in: 9.8,
                slope_out: 0.9,
            },
            AnimKey::flat(DIALOGUE_SETTLES_IN, 1.0),
            AnimKey::flat(settled_until, 1.0),
            AnimKey::flat(settled_until + DIALOGUE_SETTLES_IN, 0.0),
        ],
    )
}

/// Movement of the head, eyes, brows, nose and throat in time with the voice.
pub fn gesture_curves(speech: &Speech, options: &PerformanceOptions) -> Vec<AnimCurve> {
    let Some(voice) = Voice::of(speech) else {
        return Vec::new();
    };
    let dice = &mut Dice::seeded(options.seed ^ length_as_seed(speech));
    let glances = glances(&voice, dice);
    let brow_raises = brow_raises(&voice, dice);
    let scaled = |keys: Vec<AnimKey>| -> Vec<AnimKey> {
        keys.into_iter()
            .map(|key| AnimKey {
                value: key.value * options.liveliness,
                ..key
            })
            .collect()
    };

    let mut curves = vec![
        curve("Head Pitch", scaled(head_nods(&voice, dice))),
        curve("Head Yaw", scaled(head_sway(&voice, dice, 1.6))),
        curve("Head Roll", scaled(head_sway(&voice, dice, 1.4))),
        curve(
            "Eye Pitch",
            scaled(eye_keys(&glances, |glance| glance.pitch)),
        ),
        curve("Eye Yaw", scaled(eye_keys(&glances, |glance| glance.yaw))),
        curve(
            "Eyebrow L Raise",
            scaled(brow_keys(&brow_raises, |raise| raise.left)),
        ),
        curve(
            "Eyebrow R Raise",
            scaled(brow_keys(&brow_raises, |raise| raise.right)),
        ),
        curve(
            "Nostril_Dilate",
            scaled(pulses(&voice, dice, 0.5, 0.18..0.25, 0.1, 0.2)),
        ),
        curve(
            "Adams_Apple",
            scaled(pulses(&voice, dice, 1.0, 0.2..0.4, 0.08, 0.25)),
        ),
    ];
    if options.liveliness > 0.0 {
        curves.push(curve(
            "Blink",
            blink_keys(&blink_times(&voice, &glances, dice)),
        ));
    }
    curves.retain(|curve| curve.keys.iter().any(|key| key.value != 0.0));
    curves
}

/// Lines given the same seed would otherwise all blink and nod at the same moments.
fn length_as_seed(speech: &Speech) -> u64 {
    (speech.samples().len() as u64).rotate_left(32)
}

impl Voice {
    fn of(speech: &Speech) -> Option<Self> {
        let loudness = Loudness::of(speech);
        let starts = loudness.voice_starts()?;
        let mut stresses = loudness.stresses();
        let opens_on_a_stress = stresses
            .first()
            .is_some_and(|first| first.time - starts < 0.3);
        if !opens_on_a_stress {
            stresses.insert(
                0,
                Stress {
                    time: starts,
                    strength: 1.0,
                },
            );
        }
        Some(Self {
            starts,
            ends: loudness.voice_ends()?,
            stresses,
        })
    }
}

fn head_nods(voice: &Voice, dice: &mut Dice) -> Vec<AnimKey> {
    let mut keys = vec![AnimKey::flat(voice.starts - 0.2, 0.0)];
    let mut direction = dice.sign();
    for (index, stress) in voice.stresses.iter().enumerate() {
        let reach = if index == 0 {
            dice.between(1.5, 3.4)
        } else {
            dice.between(0.4, 2.6)
        };
        keys.push(AnimKey::flat(
            stress.time + 0.05,
            direction * reach * stress.strength.min(1.0),
        ));
        if dice.chance(0.75) {
            direction = -direction;
        }
    }
    keys.push(AnimKey::flat(voice.ends + dice.between(0.4, 1.0), 0.0));
    keys
}

fn head_sway(voice: &Voice, dice: &mut Dice, furthest: f32) -> Vec<AnimKey> {
    let mut keys = vec![AnimKey::flat(voice.starts, 0.0)];
    for stress in voice.stresses.iter().skip(1) {
        if dice.chance(0.4) {
            let lean = dice.sign() * dice.between(0.2, furthest);
            keys.push(AnimKey::flat(stress.time + 0.1, lean));
        }
    }
    keys.push(AnimKey::flat(voice.ends + dice.between(0.3, 0.8), 0.0));
    keys
}

fn glances(voice: &Voice, dice: &mut Dice) -> Vec<Glance> {
    let mut glances = Vec::new();
    let mut leaves_at = voice.starts + dice.between(0.1, 0.9);
    while leaves_at < voice.ends {
        let held_for = dice.between(0.3, 1.2);
        glances.push(Glance {
            leaves_at,
            returns_at: leaves_at + held_for,
            pitch: dice.sign() * dice.between(0.6, 2.8),
            yaw: if dice.chance(0.6) {
                dice.sign() * dice.between(0.5, 2.0)
            } else {
                0.0
            },
        });
        leaves_at += held_for + dice.between(0.6, 2.0);
    }
    glances
}

fn eye_keys(glances: &[Glance], turn: impl Fn(&Glance) -> f32) -> Vec<AnimKey> {
    glances
        .iter()
        .flat_map(|glance| {
            [
                AnimKey::flat(glance.leaves_at, 0.0),
                AnimKey::flat(glance.leaves_at + EYES_DART_IN, turn(glance)),
                AnimKey::flat(glance.returns_at, turn(glance)),
                AnimKey::flat(glance.returns_at + EYES_RETURN_IN, 0.0),
            ]
        })
        .collect()
}

/// Eyes tend to blink as they move, so a blink due near a glance waits for it.
fn blink_times(voice: &Voice, glances: &[Glance], dice: &mut Dice) -> Vec<f32> {
    let mut times = Vec::new();
    let mut due = voice.starts + dice.between(-0.1, 1.0);
    while due < voice.ends + 0.3 {
        let blink = glances
            .iter()
            .map(|glance| glance.leaves_at)
            .find(|leaves_at| (leaves_at - due).abs() < BLINK_JOINS_A_GLANCE_WITHIN)
            .unwrap_or(due);
        times.push(blink);
        due = blink + dice.between(0.9, 2.6);
    }
    times
}

fn blink_keys(times: &[f32]) -> Vec<AnimKey> {
    times
        .iter()
        .flat_map(|closed_at| {
            [
                AnimKey::flat(closed_at - EYELIDS_CLOSE_IN, 0.0),
                AnimKey::flat(*closed_at, 1.0),
                AnimKey::flat(closed_at + EYELIDS_OPEN_IN, 0.0),
            ]
        })
        .collect()
}

fn brow_raises(voice: &Voice, dice: &mut Dice) -> Vec<BrowRaise> {
    let mut raises: Vec<BrowRaise> = Vec::new();
    for stress in &voice.stresses {
        let opens_the_line = raises.is_empty();
        let brows_are_free = raises
            .last()
            .is_none_or(|last| stress.time - last.time > SHORTEST_WAIT_BETWEEN_BROW_RAISES);
        if opens_the_line || (brows_are_free && stress.strength > 0.9 && dice.chance(0.5)) {
            let height = dice.between(0.2, 0.55);
            raises.push(BrowRaise {
                time: stress.time,
                left: height * dice.between(0.75, 1.0),
                right: height * dice.between(0.75, 1.0),
                held_for: dice.between(0.4, 0.85),
            });
        }
    }
    raises
}

fn brow_keys(raises: &[BrowRaise], height: impl Fn(&BrowRaise) -> f32) -> Vec<AnimKey> {
    raises
        .iter()
        .flat_map(|raise| {
            [
                AnimKey::flat(raise.time - 0.2, 0.0),
                AnimKey::flat(raise.time + 0.05, height(raise)),
                AnimKey::flat(raise.time + raise.held_for, 0.0),
            ]
        })
        .collect()
}

fn pulses(
    voice: &Voice,
    dice: &mut Dice,
    chance_on_each_stress: f32,
    height: std::ops::Range<f32>,
    rises_in: f32,
    falls_in: f32,
) -> Vec<AnimKey> {
    let mut keys = Vec::new();
    for stress in &voice.stresses {
        if dice.chance(chance_on_each_stress) {
            keys.extend([
                AnimKey::flat(stress.time - rises_in, 0.0),
                AnimKey::flat(stress.time + 0.02, dice.between(height.start, height.end)),
                AnimKey::flat(stress.time + falls_in, 0.0),
            ]);
        }
    }
    keys
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::speech::SAMPLE_RATE;
    use crate::test_helper::anim_curve_named;

    fn three_second_line() -> Speech {
        let samples = (0..3 * SAMPLE_RATE as usize)
            .map(|index| {
                let time = index as f32 / SAMPLE_RATE as f32;
                let syllable = (time * 4.0 * std::f32::consts::PI).sin().abs();
                let voiced = if (0.5..2.5).contains(&time) { 1.0 } else { 0.0 };
                voiced * syllable * (time * 180.0 * std::f32::consts::TAU).sin() * 0.4
            })
            .collect();
        Speech::from_mono(samples, SAMPLE_RATE).unwrap()
    }

    #[test]
    fn the_dialogue_curve_holds_for_the_length_of_the_audio() {
        let dialogue = dialogue_curve(2.0);
        assert_eq!(dialogue.value_at(0.0), 0.0);
        assert_eq!(dialogue.value_at(1.0), 1.0);
        assert_eq!(dialogue.value_at(2.0), 1.0);
        assert_eq!(dialogue.value_at(2.5), 0.0);
    }

    #[test]
    fn a_very_short_line_still_gets_a_whole_dialogue_curve() {
        let times: Vec<f32> = dialogue_curve(0.2)
            .keys
            .iter()
            .map(|key| key.time)
            .collect();
        assert!(times.windows(2).all(|pair| pair[0] < pair[1]), "{times:?}");
    }

    #[test]
    fn every_gesture_starts_and_ends_at_rest() {
        let curves = gesture_curves(&three_second_line(), &PerformanceOptions::default());
        assert!(curves.len() >= 5, "only {} curves", curves.len());
        for curve in &curves {
            assert_eq!(curve.keys.first().unwrap().value, 0.0, "{}", curve.name);
            assert_eq!(curve.keys.last().unwrap().value, 0.0, "{}", curve.name);
        }
    }

    #[test]
    fn the_head_nods_as_the_line_opens() {
        let curves = gesture_curves(&three_second_line(), &PerformanceOptions::default());
        let head_pitch = anim_curve_named(&curves, "Head Pitch");
        let first_nod = head_pitch.keys[1];
        assert!((0.4..0.9).contains(&first_nod.time), "{first_nod:?}");
        assert!(
            (1.0..=3.4).contains(&first_nod.value.abs()),
            "{first_nod:?}"
        );
    }

    #[test]
    fn eyes_blink_fully_and_briefly() {
        let curves = gesture_curves(&three_second_line(), &PerformanceOptions::default());
        let blink = anim_curve_named(&curves, "Blink");
        let closed: Vec<&AnimKey> = blink.keys.iter().filter(|key| key.value == 1.0).collect();
        assert!(!closed.is_empty());
        for key in closed {
            assert!(blink.value_at(key.time - 0.2) < 0.05);
            assert!(blink.value_at(key.time + 0.2) < 0.05);
        }
    }

    #[test]
    fn the_same_seed_gives_the_same_performance_and_another_seed_a_different_one() {
        let speech = three_second_line();
        let with_seed = |seed| {
            gesture_curves(
                &speech,
                &PerformanceOptions {
                    seed,
                    ..PerformanceOptions::default()
                },
            )
        };
        assert_eq!(with_seed(3), with_seed(3));
        assert_ne!(with_seed(3), with_seed(4));
    }

    #[test]
    fn liveliness_scales_movement_down_to_nothing() {
        let speech = three_second_line();
        let with_liveliness = |liveliness| {
            gesture_curves(
                &speech,
                &PerformanceOptions {
                    liveliness,
                    ..PerformanceOptions::default()
                },
            )
        };
        let furthest = |curves: &[AnimCurve]| {
            anim_curve_named(curves, "Head Pitch")
                .keys
                .iter()
                .map(|key| key.value.abs())
                .fold(0.0, f32::max)
        };
        let lively = furthest(&with_liveliness(1.0));
        assert!((furthest(&with_liveliness(0.5)) - lively / 2.0).abs() < 1e-5);
        assert!(with_liveliness(0.0).is_empty());
    }

    #[test]
    fn lines_of_different_lengths_move_differently_with_the_same_seed() {
        let longer_line = Speech::from_mono(
            three_second_line()
                .samples()
                .iter()
                .copied()
                .chain(std::iter::repeat_n(0.0, SAMPLE_RATE as usize))
                .collect(),
            SAMPLE_RATE,
        )
        .unwrap();
        let blinks = |speech: &Speech| {
            let curves = gesture_curves(speech, &PerformanceOptions::default());
            anim_curve_named(&curves, "Blink").clone()
        };

        assert_ne!(blinks(&three_second_line()), blinks(&longer_line));
    }

    #[test]
    fn silence_is_not_performed() {
        let silence = crate::test_helper::silence(1.0);
        assert!(gesture_curves(&silence, &PerformanceOptions::default()).is_empty());
    }
}
