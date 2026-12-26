use fxarchive::{AnimCurve, AnimKey, GAME_FRAME_RATE};

pub(crate) fn curve(name: &str, keys: Vec<AnimKey>) -> AnimCurve {
    AnimCurve {
        name: name.to_owned(),
        keys: tidied(keys),
    }
}

const CLOSE_ENOUGH: f32 = 0.015;

/// The fewest keys whose curve passes close to one value per frame.
pub(crate) fn curve_through(name: &str, values_by_frame: &[f32], first_frame: i32) -> AnimCurve {
    let last = values_by_frame.len().saturating_sub(1);
    let turns_at = |frame: usize| {
        let before = values_by_frame[frame] - values_by_frame[frame - 1];
        let after = values_by_frame[frame + 1] - values_by_frame[frame];
        before * after <= 0.0 && (before != 0.0 || after != 0.0)
    };
    let key_at = |frame: usize| {
        let turning = frame == 0 || frame == last || turns_at(frame);
        let slope = if turning {
            0.0
        } else {
            (values_by_frame[frame + 1] - values_by_frame[frame - 1]) / 2.0 * GAME_FRAME_RATE
        };
        AnimKey {
            time: (first_frame + frame as i32) as f32 / GAME_FRAME_RATE,
            value: values_by_frame[frame],
            slope_in: slope,
            slope_out: slope,
        }
    };

    let mut keyed_frames: Vec<usize> = (0..values_by_frame.len())
        .filter(|frame| *frame == 0 || *frame == last || turns_at(*frame))
        .collect();
    loop {
        let fitted = AnimCurve {
            name: name.to_owned(),
            keys: keyed_frames.iter().copied().map(key_at).collect(),
        };
        let furthest_off_between = |pair: &[usize]| {
            (pair[0] + 1..pair[1])
                .map(|frame| {
                    let off = fitted.value_at(key_at(frame).time) - values_by_frame[frame];
                    (frame, off.abs())
                })
                .filter(|(_, off)| *off > CLOSE_ENOUGH)
                .max_by(|(_, one), (_, other)| one.total_cmp(other))
                .map(|(frame, _)| frame)
        };
        let missing: Vec<usize> = keyed_frames
            .windows(2)
            .filter_map(furthest_off_between)
            .collect();
        if missing.is_empty() {
            return curve(name, fitted.keys);
        }
        keyed_frames.extend(missing);
        keyed_frames.sort_unstable();
    }
}

/// In order, one to a frame, and none where the curve is only waiting.
fn tidied(mut keys: Vec<AnimKey>) -> Vec<AnimKey> {
    keys.sort_by(|earlier, later| earlier.time.total_cmp(&later.time));
    let mut one_per_frame: Vec<AnimKey> = Vec::with_capacity(keys.len());
    for key in keys {
        let key = AnimKey {
            time: (key.time * GAME_FRAME_RATE).round() / GAME_FRAME_RATE,
            ..key
        };
        match one_per_frame.last_mut() {
            Some(previous) if previous.time == key.time => *previous = key,
            _ => one_per_frame.push(key),
        }
    }
    let is_waiting = |index: usize| {
        index > 0
            && one_per_frame[index - 1..]
                .iter()
                .take(3)
                .filter(|key| key.value == one_per_frame[index].value && is_flat(key))
                .count()
                == 3
    };
    (0..one_per_frame.len())
        .filter(|index| !is_waiting(*index))
        .map(|index| one_per_frame[index])
        .collect()
}

fn is_flat(key: &AnimKey) -> bool {
    key.slope_in == 0.0 && key.slope_out == 0.0
}

#[cfg(test)]
mod tests {
    use super::*;

    fn times_and_values(curve: &AnimCurve) -> Vec<(f32, f32)> {
        curve.keys.iter().map(|key| (key.time, key.value)).collect()
    }

    #[test]
    fn a_curve_through_frames_stays_close_to_all_of_them_with_few_keys() {
        let swell = |frame: usize| {
            let time = frame as f32 / GAME_FRAME_RATE;
            (-0.5 * ((time - 1.0) / 0.1).powi(2)).exp()
                + 0.6 * (-0.5 * ((time - 1.25) / 0.07).powi(2)).exp()
        };
        let values: Vec<f32> = (0..120)
            .map(swell)
            .map(|value| if value < 0.004 { 0.0 } else { value })
            .collect();
        let fitted = curve_through("open", &values, -30);

        assert!(fitted.keys.len() < 16, "{} keys", fitted.keys.len());
        assert_eq!(fitted.keys.first().unwrap().time, -0.5);
        for (frame, value) in values.iter().enumerate() {
            let time = (frame as f32 - 30.0) / GAME_FRAME_RATE;
            assert!(
                (fitted.value_at(time) - value).abs() <= CLOSE_ENOUGH + 1e-4,
                "{time}s"
            );
        }
    }

    #[test]
    fn a_curve_through_frames_that_never_move_keeps_only_its_ends() {
        assert_eq!(curve_through("PBM", &[0.0; 50], 0).keys.len(), 2);
    }

    #[test]
    fn keys_are_put_in_order_on_whole_frames() {
        let tidy = curve(
            "open",
            vec![
                AnimKey::flat(0.504, 0.4),
                AnimKey::flat(0.0, 0.0),
                AnimKey::flat(0.254, 0.9),
            ],
        );
        assert_eq!(
            times_and_values(&tidy),
            [(0.0, 0.0), (0.25, 0.9), (0.5, 0.4)]
        );
    }

    #[test]
    fn the_later_of_two_keys_on_a_frame_wins() {
        let tidy = curve(
            "open",
            vec![AnimKey::flat(0.5, 0.2), AnimKey::flat(0.501, 0.7)],
        );
        assert_eq!(times_and_values(&tidy), [(0.5, 0.7)]);
    }

    #[test]
    fn only_the_ends_of_a_wait_are_kept() {
        let tidy = curve(
            "PBM",
            vec![
                AnimKey::flat(0.0, 0.0),
                AnimKey::flat(0.1, 0.0),
                AnimKey::flat(0.2, 0.0),
                AnimKey::flat(0.3, 0.5),
                AnimKey::flat(0.4, 0.5),
                AnimKey::flat(0.5, 0.0),
            ],
        );
        assert_eq!(
            times_and_values(&tidy),
            [(0.0, 0.0), (0.2, 0.0), (0.3, 0.5), (0.4, 0.5), (0.5, 0.0)]
        );
    }

    #[test]
    fn a_key_the_curve_swings_through_is_not_a_wait() {
        let swinging = AnimKey {
            slope_in: 2.0,
            slope_out: 2.0,
            ..AnimKey::flat(0.1, 0.0)
        };
        let tidy = curve(
            "Head Pitch",
            vec![AnimKey::flat(0.0, 0.0), swinging, AnimKey::flat(0.2, 0.0)],
        );
        assert_eq!(tidy.keys.len(), 3);
    }
}
