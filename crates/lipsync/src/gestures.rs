use fxarchive::{AnimCurve, AnimKey};

use crate::dice::Dice;
use crate::keys::curve;
use crate::loudness::{Loudness, Stress};
use crate::performance::PerformanceOptions;
use crate::speech::Speech;

const DIALOGUE_SETTLES_IN: f32 = 0.5;
const POSE_HELD_TO_THE_END_IS_LET_GO_IN: f32 = 0.5;
const HEAD_DIPS_THIS_LONG_AFTER_THE_VOICE_STARTS: f32 = 0.37;
const HEAD_KEEPS_THIS_MUCH_OF_ITS_LAST_NOD_AS_THE_VOICE_STOPS: f32 = 0.2;
const EYELIDS_CLOSE_IN: f32 = 0.13;
const EYELIDS_OPEN_IN: f32 = 0.13;
const BLINK_JOINS_A_GLANCE_WITHIN: f32 = 0.4;
const SHORTEST_WAIT_BETWEEN_BLINKS: f32 = 0.5;
const BROWS_ARE_HIGHEST_THIS_FAR_THROUGH_A_RAISE: f32 = 0.32;
const LONGEST_SQUINT: f32 = 1.9;
const SWALLOW_LASTS: f32 = 0.83;

/// When the eyes are there, until when they stay, and when they are back, counted from when
/// they leave.
struct GlanceTiming {
    there_after: f32,
    held_until: f32,
    back_after: f32,
}

const EYES_GLANCE_UP_OR_DOWN: GlanceTiming = GlanceTiming {
    there_after: 0.2,
    held_until: 0.32,
    back_after: 1.05,
};
const EYES_GLANCE_ASIDE: GlanceTiming = GlanceTiming {
    there_after: 0.13,
    held_until: 0.27,
    back_after: 0.87,
};

struct Voice {
    starts: f32,
    ends: f32,
    stresses: Vec<Stress>,
}

struct Glance {
    leaves_at: f32,
    pitch: f32,
    yaw: Option<f32>,
}

struct BrowRaise {
    starts: f32,
    lasts: f32,
    left: f32,
    right: f32,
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

/// Movement of the head, eyes, brows and throat around the voice. Each movement has the shape
/// and size the game's own lines give it. The dice only choose which happen, when and how far.
/// Nothing but a blink or a swallow starts once the voice has stopped.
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
                slope_in: key.slope_in * options.liveliness,
                slope_out: key.slope_out * options.liveliness,
                ..key
            })
            .collect()
    };

    let mut curves = vec![
        curve("Head Pitch", scaled(head_nods(&voice, dice))),
        curve("Head Yaw", scaled(head_leans(&voice, dice))),
        curve("Head Roll", scaled(head_leans(&voice, dice))),
        curve("Eye Pitch", scaled(eye_pitch_keys(&glances, &voice))),
        curve("Eye Yaw", scaled(eye_yaw_keys(&glances, &voice))),
        curve(
            "Eyebrow L Raise",
            scaled(brow_keys(&brow_raises, |raise| raise.left)),
        ),
        curve(
            "Eyebrow R Raise",
            scaled(brow_keys(&brow_raises, |raise| raise.right)),
        ),
        curve("Squint", scaled(squints(&voice, dice))),
        curve("Adams_Apple_Swallow", scaled(swallows(&voice, dice))),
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
        Some(Self {
            starts: loudness.voice_starts()?,
            ends: loudness.voice_ends()?,
            stresses: loudness.stresses(),
        })
    }

    /// When each of a run of movements starts. Short lines often go without, so the first is
    /// left to chance, and when it is skipped the run starts later if the line lasts that long.
    fn moments(
        &self,
        dice: &mut Dice,
        first_within: std::ops::Range<f32>,
        chance_of_first: f32,
        otherwise_waits: std::ops::Range<f32>,
        until: f32,
        mut next_after: impl FnMut(&mut Dice) -> f32,
    ) -> Vec<f32> {
        let mut moment = self.starts + dice.between(first_within.start, first_within.end);
        if !dice.chance(chance_of_first) {
            moment += dice.between(otherwise_waits.start, otherwise_waits.end);
        }
        let mut moments = Vec::new();
        while moment < until {
            moments.push(moment);
            moment += next_after(dice);
        }
        moments
    }
}

/// The head dips as the line opens, or lifts just ahead of it, then nods on the stresses, the
/// last one hardest. As the voice stops it has eased most of the way back, and it takes a
/// second or two over the rest.
fn head_nods(voice: &Voice, dice: &mut Dice) -> Vec<AnimKey> {
    let mut keys = Vec::new();
    let mut last_nod = if dice.chance(0.7) {
        let leaves_rest_at = if dice.chance(0.15) {
            voice.starts - dice.between(0.1, 0.5)
        } else {
            voice.starts + 0.03
        };
        keys.push(AnimKey::flat(leaves_rest_at, 0.0));
        AnimKey::flat(
            voice.starts + HEAD_DIPS_THIS_LONG_AFTER_THE_VOICE_STARTS,
            -dice.between(1.3, 3.6),
        )
    } else {
        keys.push(AnimKey::flat(voice.starts - dice.between(0.17, 0.43), 0.0));
        AnimKey::flat(
            voice.starts + dice.between(0.05, 0.12),
            dice.between(2.0, 3.9),
        )
    };
    keys.push(last_nod);

    let stresses_after_the_opening: Vec<&Stress> = voice
        .stresses
        .iter()
        .filter(|stress| stress.time > last_nod.time + 0.4)
        .collect();
    for (index, stress) in stresses_after_the_opening.iter().enumerate() {
        let closes_the_line = index + 1 == stresses_after_the_opening.len();
        let nod = if closes_the_line {
            dice.between(1.9, 4.0) * if dice.chance(0.8) { 1.0 } else { -1.0 }
        } else {
            let same_side = if dice.chance(0.7) { 1.0 } else { -1.0 };
            dice.between(0.4, 2.4) * same_side * last_nod.value.signum()
        };
        last_nod = AnimKey::flat(stress.time + 0.05, nod * stress.strength.min(1.0));
        keys.push(last_nod);
    }

    let eased_at = (voice.ends + dice.between(-0.5, 0.7)).max(last_nod.time + 0.25);
    let eased_to = last_nod.value * HEAD_KEEPS_THIS_MUCH_OF_ITS_LAST_NOD_AS_THE_VOICE_STOPS;
    let at_rest = eased_at + dice.between(0.9, 2.4);
    keys.push(AnimKey {
        time: eased_at,
        value: eased_to,
        slope_in: (eased_to - last_nod.value) / (eased_at - last_nod.time),
        slope_out: -eased_to / (at_rest - eased_at),
    });
    keys.push(AnimKey::flat(at_rest, 0.0));
    keys
}

/// The head turns or tilts a little and comes back, one lean after another. Now and then it
/// keeps a lean to the end of the line.
fn head_leans(voice: &Voice, dice: &mut Dice) -> Vec<AnimKey> {
    let mut keys = Vec::new();
    let mut leans_at = voice.starts + dice.between(0.1, 0.8);
    if !dice.chance(0.68) {
        leans_at += dice.between(0.8, 6.0);
    }
    while leans_at < voice.ends - 0.2 {
        let lean = dice.sign()
            * if dice.chance(0.12) {
                1.6
            } else {
                dice.between(0.1, 1.75)
            };
        keys.push(AnimKey::flat(leans_at, 0.0));
        if dice.chance(0.3) {
            let leaning_at = leans_at + dice.between(0.5, 0.7);
            let let_go_at = voice.ends.max(leaning_at);
            keys.extend([
                AnimKey::flat(leaning_at, lean),
                AnimKey::flat(let_go_at, lean),
                AnimKey::flat(let_go_at + POSE_HELD_TO_THE_END_IS_LET_GO_IN, 0.0),
            ]);
            break;
        }
        let leaning_at = leans_at + dice.between(0.25, 0.6);
        let back_at = leaning_at + dice.between(0.9, 1.4);
        keys.extend([AnimKey::flat(leaning_at, lean), AnimKey::flat(back_at, 0.0)]);
        leans_at = back_at + dice.between(0.0, 0.6);
    }
    keys
}

/// The eyes are rarely still while someone speaks. They glance up or down by one of three
/// fixed amounts, about half the time aside as well, and are hardly back before the next.
fn glances(voice: &Voice, dice: &mut Dice) -> Vec<Glance> {
    let between_glances =
        |dice: &mut Dice| EYES_GLANCE_UP_OR_DOWN.back_after + dice.between(0.0, 0.5);
    let moments = voice.moments(
        dice,
        -0.25..0.5,
        0.92,
        0.5..2.0,
        voice.ends - EYES_GLANCE_UP_OR_DOWN.held_until,
        between_glances,
    );
    moments
        .into_iter()
        .enumerate()
        .map(|(index, leaves_at)| {
            let height = if dice.chance(0.45) {
                2.8
            } else if dice.chance(0.73) {
                1.68
            } else {
                1.12
            };
            let chance_of_looking_aside = if index == 0 { 0.45 } else { 0.75 };
            Glance {
                leaves_at,
                pitch: height * if dice.chance(0.79) { 1.0 } else { -1.0 },
                yaw: dice
                    .chance(chance_of_looking_aside)
                    .then(|| if dice.chance(0.62) { 1.12 } else { -1.12 }),
            }
        })
        .collect()
}

fn eye_pitch_keys(glances: &[Glance], voice: &Voice) -> Vec<AnimKey> {
    glances
        .iter()
        .flat_map(|glance| {
            glance_keys(
                glance.leaves_at,
                glance.pitch,
                &EYES_GLANCE_UP_OR_DOWN,
                voice,
            )
        })
        .collect()
}

fn eye_yaw_keys(glances: &[Glance], voice: &Voice) -> Vec<AnimKey> {
    glances
        .iter()
        .filter_map(|glance| Some((glance.leaves_at, glance.yaw?)))
        .flat_map(|(leaves_at, yaw)| glance_keys(leaves_at, yaw, &EYES_GLANCE_ASIDE, voice))
        .collect()
}

/// A glance the voice stops during is held until it has, then let go with the line.
fn glance_keys(leaves_at: f32, turn: f32, timing: &GlanceTiming, voice: &Voice) -> [AnimKey; 4] {
    let held_until = leaves_at + timing.held_until;
    let (held_until, back_at) = if leaves_at + timing.back_after > voice.ends {
        let let_go_at = voice.ends.max(held_until);
        (let_go_at, let_go_at + POSE_HELD_TO_THE_END_IS_LET_GO_IN)
    } else {
        (held_until, leaves_at + timing.back_after)
    };
    [
        AnimKey::flat(leaves_at, 0.0),
        AnimKey::flat(leaves_at + timing.there_after, turn),
        AnimKey::flat(held_until, turn),
        AnimKey::flat(back_at, 0.0),
    ]
}

/// Eyes tend to blink as they move, so a blink due near a glance waits for it.
fn blink_times(voice: &Voice, glances: &[Glance], dice: &mut Dice) -> Vec<f32> {
    let mut times: Vec<f32> = Vec::new();
    let mut due = voice.starts + dice.between(0.0, 1.3);
    while due < voice.ends + 0.3 {
        let earliest = times
            .last()
            .map_or(f32::MIN, |last| last + SHORTEST_WAIT_BETWEEN_BLINKS);
        let blink = glances
            .iter()
            .map(|glance| glance.leaves_at)
            .find(|leaves_at| {
                (leaves_at - due).abs() < BLINK_JOINS_A_GLANCE_WITHIN && *leaves_at >= earliest
            })
            .unwrap_or(due);
        times.push(blink);
        due = blink + dice.between(0.6, 2.3);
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

/// The brows go up as the line opens and again on later stresses. One time in five they draw
/// down instead.
fn brow_raises(voice: &Voice, dice: &mut Dice) -> Vec<BrowRaise> {
    let raise = |starts: f32, lasts: f32, dice: &mut Dice| {
        let height = if dice.chance(0.8) {
            dice.between(0.22, 0.7)
        } else {
            -dice.between(0.2, 0.4)
        };
        BrowRaise {
            starts,
            lasts,
            left: height * dice.between(0.75, 1.0),
            right: height * dice.between(0.75, 1.0),
        }
    };
    let mut raises: Vec<BrowRaise> = Vec::new();
    if dice.chance(0.68) {
        let lasts = dice.between(0.9, 1.9);
        raises.push(raise(voice.starts + dice.between(-0.35, 0.3), lasts, dice));
    }
    let mut brows_are_free_at = raises
        .last()
        .map_or(voice.starts + 0.5, |opening| opening.starts + opening.lasts);
    for stress in &voice.stresses {
        let lasts = dice.between(0.9, 1.9);
        let starts = stress.time - lasts * BROWS_ARE_HIGHEST_THIS_FAR_THROUGH_A_RAISE;
        if starts < brows_are_free_at || !dice.chance(0.7) {
            continue;
        }
        raises.push(raise(starts, lasts, dice));
        brows_are_free_at = starts + lasts + dice.between(0.0, 0.9);
    }
    raises
}

fn brow_keys(raises: &[BrowRaise], height: impl Fn(&BrowRaise) -> f32) -> Vec<AnimKey> {
    raises
        .iter()
        .flat_map(|raise| {
            let highest_at =
                raise.starts + raise.lasts * BROWS_ARE_HIGHEST_THIS_FAR_THROUGH_A_RAISE;
            [
                AnimKey::flat(raise.starts, 0.0),
                AnimKey::flat(highest_at, height(raise)),
                AnimKey::flat(raise.starts + raise.lasts, 0.0),
            ]
        })
        .collect()
}

/// The eyes narrow for a second or so, mostly in longer lines.
fn squints(voice: &Voice, dice: &mut Dice) -> Vec<AnimKey> {
    let moments = voice.moments(dice, -0.2..2.0, 0.45, 2.0..8.0, voice.ends - 0.3, |dice| {
        LONGEST_SQUINT + dice.between(0.0, 2.6)
    });
    moments
        .into_iter()
        .flat_map(|starts| {
            let lasts = dice.between(0.9, LONGEST_SQUINT);
            let narrowest = dice.between(0.35, 0.56);
            [
                AnimKey::flat(starts, 0.0),
                AnimKey::flat(starts + 0.18 * lasts, 0.75 * narrowest),
                AnimKey::flat(starts + 0.34 * lasts, narrowest),
                AnimKey::flat(starts + lasts, 0.0),
            ]
        })
        .collect()
}

/// A swallow always takes the same time. One may still come in the second after the voice
/// stops.
fn swallows(voice: &Voice, dice: &mut Dice) -> Vec<AnimKey> {
    let moments = voice.moments(dice, 0.1..2.9, 0.7, 3.0..12.0, voice.ends + 1.0, |dice| {
        SWALLOW_LASTS + dice.between(0.6, 2.7)
    });
    moments
        .into_iter()
        .flat_map(|starts| {
            let highest = dice.between(0.65, 0.8);
            [
                AnimKey::flat(starts, 0.0),
                AnimKey::flat(starts + 0.18, 0.3 * highest),
                AnimKey::flat(starts + 0.33, highest),
                AnimKey::flat(starts + 0.65, 0.19 * highest),
                AnimKey::flat(starts + SWALLOW_LASTS, 0.0),
            ]
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::speech::SAMPLE_RATE;
    use crate::test_helper::anim_curve_named;

    const VOICE_STARTS: f32 = 0.5;
    const VOICE_ENDS: f32 = 2.5;

    fn three_second_line() -> Speech {
        let samples = (0..3 * SAMPLE_RATE as usize)
            .map(|index| {
                let time = index as f32 / SAMPLE_RATE as f32;
                let syllable = (time * 4.0 * std::f32::consts::PI).sin().abs();
                let voiced = if (VOICE_STARTS..VOICE_ENDS).contains(&time) {
                    1.0
                } else {
                    0.0
                };
                voiced * syllable * (time * 180.0 * std::f32::consts::TAU).sin() * 0.4
            })
            .collect();
        Speech::from_mono(samples, SAMPLE_RATE).unwrap()
    }

    fn performed_with_seed(seed: u64) -> Vec<AnimCurve> {
        gesture_curves(
            &three_second_line(),
            &PerformanceOptions {
                seed,
                ..PerformanceOptions::default()
            },
        )
    }

    fn curves_named(name: &str) -> Vec<AnimCurve> {
        (0..40)
            .flat_map(performed_with_seed)
            .filter(|curve| curve.name == name)
            .collect()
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
        for seed in 0..40 {
            let curves = performed_with_seed(seed);
            assert!(curves.len() >= 4, "only {} curves", curves.len());
            for curve in &curves {
                assert_eq!(curve.keys.first().unwrap().value, 0.0, "{}", curve.name);
                assert_eq!(curve.keys.last().unwrap().value, 0.0, "{}", curve.name);
            }
        }
    }

    #[test]
    fn the_head_moves_as_the_line_opens() {
        for head_pitch in curves_named("Head Pitch") {
            let first_nod = head_pitch.keys[1];
            let dips = first_nod.value < 0.0;
            let expected_at = if dips { 0.85..0.9 } else { 0.5..0.65 };
            assert!(expected_at.contains(&first_nod.time), "{first_nod:?}");
            assert!(
                (1.3..=3.9).contains(&first_nod.value.abs()),
                "{first_nod:?}"
            );
        }
    }

    #[test]
    fn the_head_takes_its_time_settling_once_the_voice_has_stopped() {
        for head_pitch in curves_named("Head Pitch") {
            let [.., eased, at_rest] = head_pitch.keys[..] else {
                panic!("too few keys");
            };
            assert!(
                (-0.55..0.75).contains(&(eased.time - VOICE_ENDS)),
                "{eased:?}"
            );
            assert!(eased.value.abs() < 1.0, "{eased:?}");
            assert!(at_rest.time - eased.time > 0.85, "{at_rest:?}");
        }
    }

    #[test]
    fn glances_are_the_sizes_the_game_uses() {
        for eye_pitch in curves_named("Eye Pitch") {
            for key in &eye_pitch.keys {
                assert!([0.0, 1.12, 1.68, 2.8].contains(&key.value.abs()), "{key:?}");
            }
        }
        for eye_yaw in curves_named("Eye Yaw") {
            for key in &eye_yaw.keys {
                assert!([0.0, 1.12].contains(&key.value.abs()), "{key:?}");
            }
        }
    }

    #[test]
    fn only_blinks_and_swallows_start_once_the_voice_has_stopped() {
        for seed in 0..40 {
            for curve in performed_with_seed(seed) {
                if ["Blink", "Adams_Apple_Swallow"].contains(&curve.name.as_str()) {
                    continue;
                }
                let leaves_rest_at = curve
                    .keys
                    .windows(2)
                    .filter(|pair| pair[0].value == 0.0 && pair[1].value != 0.0)
                    .map(|pair| pair[0].time);
                for time in leaves_rest_at {
                    assert!(time <= VOICE_ENDS, "{} at {time}", curve.name);
                }
            }
        }
    }

    #[test]
    fn a_glance_held_as_the_voice_stops_is_let_go_with_the_line() {
        let held: Vec<AnimCurve> = ["Eye Pitch", "Eye Yaw"]
            .into_iter()
            .flat_map(curves_named)
            .filter(|curve| curve.value_at(VOICE_ENDS) != 0.0)
            .collect();
        assert!(!held.is_empty());
        for curve in held {
            let back_at = curve.keys.last().unwrap().time;
            assert!(
                (back_at - VOICE_ENDS - POSE_HELD_TO_THE_END_IS_LET_GO_IN).abs() < 0.03,
                "{} is back at {back_at}",
                curve.name
            );
        }
    }

    #[test]
    fn the_head_sometimes_keeps_a_lean_to_the_end_of_the_line() {
        let leans: Vec<AnimCurve> = ["Head Yaw", "Head Roll"]
            .into_iter()
            .flat_map(curves_named)
            .collect();
        let kept = leans.iter().filter(|lean| {
            let [.., leaning, let_go, _] = lean.keys[..] else {
                return false;
            };
            leaning.value == let_go.value && (let_go.time - VOICE_ENDS).abs() < 0.03
        });
        assert!((5..leans.len() - 5).contains(&kept.count()));
    }

    #[test]
    fn eyes_blink_fully_and_briefly() {
        let blinks = curves_named("Blink");
        assert!(blinks.len() > 30);
        for blink in blinks {
            let closed: Vec<&AnimKey> = blink.keys.iter().filter(|key| key.value == 1.0).collect();
            assert!(!closed.is_empty());
            for key in closed {
                assert!(blink.value_at(key.time - 0.2) < 0.05);
                assert!(blink.value_at(key.time + 0.2) < 0.05);
            }
        }
    }

    #[test]
    fn a_swallow_always_takes_the_same_time() {
        let swallows = curves_named("Adams_Apple_Swallow");
        assert!(!swallows.is_empty());
        for swallow in swallows {
            for one in swallow.keys.chunks(5) {
                assert!((one[4].time - one[0].time - SWALLOW_LASTS).abs() < 0.03);
                assert!((0.65..0.8).contains(&one[2].value));
            }
        }
    }

    #[test]
    fn the_same_seed_gives_the_same_performance_and_another_seed_a_different_one() {
        assert_eq!(performed_with_seed(3), performed_with_seed(3));
        assert_ne!(performed_with_seed(3), performed_with_seed(4));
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
