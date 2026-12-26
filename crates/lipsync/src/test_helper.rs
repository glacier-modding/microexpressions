use fxarchive::AnimCurve;

use crate::speech::{SAMPLE_RATE, Speech};

pub(crate) fn anim_curve_named<'a>(curves: &'a [AnimCurve], name: &str) -> &'a AnimCurve {
    curves
        .iter()
        .find(|curve| curve.name == name)
        .unwrap_or_else(|| panic!("no {name} curve"))
}

pub(crate) fn silence(seconds: f32) -> Speech {
    speech_with_bursts(&[], seconds)
}

/// A tone that swells and fades once for each `(from, until, level)`.
pub(crate) fn speech_with_bursts(bursts: &[(f32, f32, f32)], seconds: f32) -> Speech {
    let samples = (0..(seconds * SAMPLE_RATE as f32) as usize)
        .map(|index| {
            let time = index as f32 / SAMPLE_RATE as f32;
            let level = bursts
                .iter()
                .find(|(from, until, _)| (*from..*until).contains(&time))
                .map_or(0.0, |(from, until, level)| {
                    level * (std::f32::consts::PI * (time - from) / (until - from)).sin()
                });
            level * (time * 220.0 * std::f32::consts::TAU).sin()
        })
        .collect();
    Speech::from_mono(samples, SAMPLE_RATE).unwrap()
}
