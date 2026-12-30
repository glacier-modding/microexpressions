use crate::speech_target::SpeechTarget::{self, *};

const TARGET_COUNT: usize = SpeechTarget::ALL.len();
const PULL_OF_SILENCE: f32 = 0.5;
const PULL_OF_A_WORDLESS_SOUND: f32 = 5.0;

/// Where a sound pulls each speech target and how hard. The lips have to meet for a `p`, so it
/// pulls `open` hard towards nothing; a `t` is made by the tongue and leaves the jaw to the
/// surrounding sounds.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MouthShape {
    towards: [f32; TARGET_COUNT],
    strengths: [f32; TARGET_COUNT],
}

/// How far each speech target is blended in at one moment.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Pose {
    weights: [f32; TARGET_COUNT],
}

type SoundsWithTheirPull = (
    &'static [&'static str],
    [f32; TARGET_COUNT],
    [f32; TARGET_COUNT],
);

/// Sounds in IPA. Under each, where it pulls every target in the order of `SpeechTarget::ALL`,
/// then how hard. Both were fitted to the game's own lines.
#[rustfmt::skip]
const SHAPES_BY_SOUND: &[SoundsWithTheirPull] = &[
    (&["p", "b", "m", "ɸ", "β"],
        [0.00, 0.00, 0.00, 0.81, 0.00, 0.00, 0.00, 0.00, 0.00, 0.00, 0.00],
        [16.7,  4.3,  5.6,  1.2,  0.1,  1.9,  0.3,  0.3,  2.2,  9.0, 11.8]),
    (&["f", "v", "ʋ"],
        [0.00, 0.00, 0.00, 0.00, 0.73, 0.00, 0.00, 0.00, 0.00, 0.00, 0.00],
        [16.3,  2.5,  4.6,  0.2,  1.1,  2.2,  0.2,  0.3,  0.1, 30.0, 23.9]),
    (&["θ", "ð"],
        [0.52, 0.00, 0.00, 0.00, 0.00, 0.00, 0.00, 0.00, 0.98, 0.00, 0.00],
        [ 2.6,  1.7,  6.2,  0.1,  0.3,  0.1,  0.7,  0.9, 30.0,  9.2,  8.6]),
    (&["t", "d", "n", "l", "ɾ", "ŋ", "ɲ", "ɳ", "ɴ", "N", "ʈ", "ɖ", "ɭ", "ɫ", "ɬ"],
        [0.48, 0.00, 0.00, 0.00, 0.00, 0.08, 0.00, 0.85, 0.00, 0.20, 0.15],
        [ 1.0,  0.7,  3.9,  0.4,  0.3,  0.1,  0.6,  1.4,  7.8,  2.2,  2.2]),
    (&["s", "z"],
        [0.16, 0.56, 0.00, 0.00, 0.00, 0.00, 0.00, 0.49, 0.00, 0.00, 0.00],
        [ 2.0,  1.9,  8.4,  0.4,  0.6,  1.1,  0.6,  0.7, 10.8, 16.9, 11.7]),
    (&["ʃ", "ʒ", "tʃ", "dʒ", "ɕ", "ʑ", "tɕ", "dʑ", "ʂ", "ʐ", "S", "Z", "tS", "dZ"],
        [0.00, 0.00, 0.00, 0.00, 0.00, 0.80, 0.00, 0.52, 0.00, 0.00, 0.00],
        [ 2.9,  4.8, 11.0,  0.8,  0.2,  7.8,  0.7,  1.8, 10.0, 10.0,  4.9]),
    (&["k", "ɡ", "x", "ɣ", "q", "χ", "c", "ɟ", "ʁ", "X"],
        [0.25, 0.00, 0.00, 0.00, 0.00, 0.05, 0.90, 0.07, 0.00, 0.19, 0.18],
        [ 1.1,  1.1,  3.4,  0.6,  0.4,  0.1,  1.2,  0.6, 12.5,  0.8,  0.8]),
    (&["h", "ʔ", "ħ", "ʕ"],
        [0.00, 0.00, 0.00, 0.00, 0.00, 0.00, 0.00, 0.15, 0.00, 0.05, 0.06],
        [ 1.2,  1.6,  3.8,  0.3,  0.5,  1.7,  0.4,  0.5,  0.1,  0.8,  0.4]),
    (&["ɹ", "ɻ"],
        [0.00, 0.00, 0.58, 0.00, 0.00, 0.05, 0.00, 0.48, 0.00, 0.00, 0.00],
        [ 2.4,  2.8,  5.4,  0.4,  0.2,  2.1,  0.7,  0.6,  0.2,  8.7,  9.9]),
    (&["r", "ɽ"],
        [0.21, 0.00, 0.11, 0.00, 0.00, 0.07, 0.11, 0.34, 0.00, 0.10, 0.00],
        [ 2.3,  0.1,  6.5,  0.5, 30.0, 30.0,  1.9, 17.1,  1.4, 30.0, 30.0]),
    (&["w"],
        [0.00, 0.00, 0.91, 0.00, 0.00, 0.00, 0.00, 0.00, 0.00, 0.00, 0.00],
        [ 3.0,  4.5, 13.5,  0.2,  1.2,  2.0,  0.9,  0.6,  6.8,  5.8,  5.0]),
    (&["j", "ʝ", "ç", "ʎ"],
        [0.00, 0.00, 0.00, 0.00, 0.00, 0.13, 0.00, 0.42, 0.18, 0.00, 0.00],
        [ 2.9,  4.5, 18.8,  0.3,  0.4,  7.1,  0.7,  1.0,  0.4, 13.4, 23.6]),
    (&["i"],
        [0.40, 0.79, 0.00, 0.00, 0.00, 0.00, 0.00, 0.21, 0.00, 0.00, 0.00],
        [ 4.9, 17.5,  3.3,  0.7,  0.6,  2.7,  0.8,  0.5, 19.1, 28.8, 29.7]),
    (&["ɪ", "ᵻ", "ɨ"],
        [0.52, 0.66, 0.00, 0.00, 0.00, 0.00, 0.39, 0.05, 0.00, 0.00, 0.00],
        [ 4.9,  7.8,  4.4,  0.6,  0.6,  2.2,  0.9,  1.0, 11.2,  1.4,  3.2]),
    (&["e", "ɛ"],
        [0.48, 0.60, 0.00, 0.00, 0.00, 0.00, 0.40, 0.06, 0.00, 0.30, 0.00],
        [ 6.4,  8.2,  5.1,  0.7,  0.8,  2.5,  0.9,  1.4, 22.0, 30.0,  4.1]),
    (&["æ"],
        [0.49, 0.61, 0.00, 0.00, 0.00, 0.00, 0.38, 0.00, 0.00, 0.21, 0.00],
        [ 7.4,  8.3,  2.4,  0.7,  0.7,  3.1,  1.2,  1.4, 15.6, 30.0,  4.3]),
    (&["a", "ä"],
        [0.31, 0.26, 0.00, 0.00, 0.00, 0.00, 0.16, 0.00, 0.00, 0.17, 0.08],
        [ 7.8, 28.5,  8.5,  1.4,  1.9,  6.6,  3.6,  2.4, 29.3, 30.0, 29.7]),
    (&["ə", "ɐ", "ʌ", "ɯ", "ɤ"],
        [0.49, 0.59, 0.00, 0.00, 0.00, 0.00, 0.40, 0.00, 0.00, 0.21, 0.20],
        [ 3.7,  8.0,  3.5,  0.4,  0.9,  2.3,  0.8,  0.8, 15.5, 10.4, 16.6]),
    (&["ɚ", "ɝ", "ɜː"],
        [0.39, 0.00, 0.00, 0.00, 0.00, 0.38, 0.07, 0.42, 0.00, 0.27, 0.00],
        [ 6.0,  3.8,  3.9,  0.5,  0.4,  5.0,  0.5,  0.5, 10.1, 28.2, 15.0]),
    (&["ɑ"],
        [0.45, 0.00, 0.00, 0.00, 0.00, 0.00, 0.00, 0.00, 0.00, 0.25, 0.25],
        [ 8.5,  5.9,  8.7,  0.8,  0.8,  1.3,  0.9,  1.3, 20.8, 30.0, 30.0]),
    (&["ɔ", "ɒ"],
        [0.43, 0.00, 0.14, 0.00, 0.00, 0.00, 0.00, 0.06, 0.00, 0.22, 0.26],
        [ 9.8,  4.3,  6.2,  0.9,  0.8,  1.8,  0.8,  1.2,  8.7, 30.0, 30.0]),
    (&["o"],
        [0.32, 0.00, 0.31, 0.00, 0.00, 0.00, 0.00, 0.22, 0.00, 0.09, 0.17],
        [30.0, 17.1, 30.0,  1.4,  1.9,  6.1,  2.2,  3.2, 30.0, 30.0, 30.0]),
    (&["u", "ũ", "ʉ", "y", "ø", "œ", "ɵ"],
        [0.36, 0.00, 0.39, 0.00, 0.00, 0.08, 0.00, 0.31, 0.00, 0.00, 0.00],
        [ 5.5,  8.2, 21.7,  0.7,  0.5, 15.2,  1.0,  0.9, 28.3, 22.8, 30.0]),
    (&["ʊ"],
        [0.38, 0.00, 0.11, 0.00, 0.00, 0.45, 0.00, 0.21, 0.00, 0.00, 0.00],
        [ 4.8,  6.3,  2.2,  1.5,  1.1,  8.3,  0.5,  1.7, 26.4, 30.0, 30.0]),
    (&["aɪ"],
        [0.47, 0.69, 0.00, 0.00, 0.00, 0.00, 0.31, 0.00, 0.00, 0.11, 0.00],
        [11.9, 30.0,  6.7,  1.0,  1.1,  5.8,  1.2,  1.3, 24.3, 30.0, 21.7]),
    (&["eɪ"],
        [0.38, 0.26, 0.00, 0.00, 0.00, 0.00, 0.00, 0.31, 0.00, 0.43, 0.00],
        [ 7.5,  9.7,  3.4,  0.5,  0.9,  4.5,  0.7,  0.5, 30.0, 23.1, 30.0]),
    (&["oʊ"],
        [0.39, 0.00, 0.42, 0.00, 0.00, 0.00, 0.00, 0.29, 0.00, 0.00, 0.20],
        [ 5.9,  3.7, 25.4,  0.4,  0.4,  2.8,  0.9,  0.8, 25.0, 20.4, 30.0]),
    (&["aʊ"],
        [0.48, 0.40, 0.14, 0.00, 0.00, 0.24, 0.27, 0.05, 0.00, 0.00, 0.00],
        [ 9.8,  2.5,  6.7,  0.9,  1.1, 30.0,  1.0,  2.1, 23.3, 13.1, 30.0]),
];

/// What the game's own lines do for a voiced sound that is not speech, such as a grunt.
const WORDLESS: &[(SpeechTarget, f32)] = &[(Open, 0.35), (Wide, 0.35)];

impl MouthShape {
    pub fn towards(&self, target: SpeechTarget) -> f32 {
        self.towards[target as usize]
    }

    pub fn strength(&self, target: SpeechTarget) -> f32 {
        self.strengths[target as usize]
    }

    pub(crate) fn silence() -> Self {
        Self {
            towards: [0.0; TARGET_COUNT],
            strengths: [PULL_OF_SILENCE; TARGET_COUNT],
        }
    }

    pub(crate) fn wordless() -> Self {
        let mut shape = Self {
            towards: [0.0; TARGET_COUNT],
            strengths: [PULL_OF_A_WORDLESS_SOUND; TARGET_COUNT],
        };
        for (target, towards) in WORDLESS {
            shape.towards[*target as usize] = *towards;
        }
        shape
    }

    pub(crate) fn relaxed_to(mut self, fraction: f32) -> Self {
        self.towards
            .iter_mut()
            .for_each(|towards| *towards *= fraction);
        self
    }

    /// `None` for anything that is not a speech sound.
    pub fn of_phoneme(phoneme: &str) -> Option<Self> {
        if is_marker(phoneme) {
            return None;
        }
        Self::of_sound(phoneme).or_else(|| {
            let without_modifiers: String = phoneme
                .chars()
                .filter(|symbol| Self::of_symbol(*symbol).is_some())
                .collect();
            Self::of_sound(&without_modifiers)
                .or_else(|| Self::blend(without_modifiers.chars().filter_map(Self::of_symbol)))
        })
    }

    fn of_sound(sound: &str) -> Option<Self> {
        let (_, towards, strengths) = SHAPES_BY_SOUND
            .iter()
            .find(|(sounds, _, _)| sounds.contains(&sound))?;
        Some(Self {
            towards: *towards,
            strengths: *strengths,
        })
    }

    fn of_symbol(symbol: char) -> Option<Self> {
        Self::of_sound(symbol.encode_utf8(&mut [0; 4]))
    }

    fn blend(shapes: impl Iterator<Item = Self>) -> Option<Self> {
        let shapes: Vec<Self> = shapes.collect();
        if shapes.is_empty() {
            return None;
        }
        let share = 1.0 / shapes.len() as f32;
        let settled = Pose::settled_between(shapes.iter().map(|shape| (*shape, share)), 0.0);
        Some(Self {
            towards: settled.weights,
            strengths: std::array::from_fn(|target| {
                shapes
                    .iter()
                    .map(|shape| shape.strengths[target] * share)
                    .sum()
            }),
        })
    }
}

impl Pose {
    pub fn weight(&self, target: SpeechTarget) -> f32 {
        self.weights[target as usize]
    }

    /// Where every target settles when each shape pulls on it, as hard as the shape does for
    /// that target times how near its sound is, and rest pulls back.
    pub fn settled_between(
        pulls: impl Iterator<Item = (MouthShape, f32)>,
        pull_of_rest: f32,
    ) -> Self {
        let mut pulled = [0.0; TARGET_COUNT];
        let mut all_pulls = [pull_of_rest; TARGET_COUNT];
        for (shape, nearness) in pulls {
            for target in 0..TARGET_COUNT {
                let pull = shape.strengths[target] * nearness;
                pulled[target] += pull * shape.towards[target];
                all_pulls[target] += pull;
            }
        }
        Self {
            weights: std::array::from_fn(|target| {
                if all_pulls[target] > 0.0 {
                    pulled[target] / all_pulls[target]
                } else {
                    0.0
                }
            }),
        }
    }
}

fn is_marker(phoneme: &str) -> bool {
    phoneme.starts_with('<') && phoneme.ends_with('>')
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shape(phoneme: &str) -> MouthShape {
        MouthShape::of_phoneme(phoneme).unwrap_or_else(|| panic!("{phoneme} has no shape"))
    }

    fn settled(pulls: &[(&str, f32)], pull_of_rest: f32) -> Pose {
        Pose::settled_between(
            pulls.iter().map(|(phoneme, near)| (shape(phoneme), *near)),
            pull_of_rest,
        )
    }

    #[test]
    fn lips_meet_for_p_b_and_m() {
        for phoneme in ["p", "b", "m"] {
            assert!(shape(phoneme).towards(LipsClosed) > 0.5);
            assert_eq!(shape(phoneme).towards(Open), 0.0);
        }
        assert!(shape("a").towards(LipsClosed) < 0.05);
    }

    #[test]
    fn closing_the_lips_overrules_a_vowel_but_a_tongue_sound_does_not() {
        let vowel = shape("ɑ").towards(Open);
        assert!(settled(&[("p", 1.0), ("ɑ", 1.0)], 0.0).weight(Open) < vowel * 0.4);
        assert!(settled(&[("k", 1.0), ("ɑ", 1.0)], 0.0).weight(Open) > vowel * 0.9);
    }

    #[test]
    fn length_stress_and_tone_marks_do_not_change_a_shape() {
        assert_eq!(shape("iː"), shape("i"));
        assert_eq!(shape("tʃʰ"), shape("tʃ"));
        assert_eq!(shape("u5"), shape("u"));
        assert_eq!(shape("ɑ̃"), shape("ɑ"));
    }

    #[test]
    fn sounds_made_of_several_symbols_blend_their_shapes() {
        let glide = shape("ɔɪ");
        let halves = [shape("ɔ"), shape("ɪ")];
        assert_eq!(
            glide.strength(Open),
            (halves[0].strength(Open) + halves[1].strength(Open)) / 2.0
        );
        let towards = halves.map(|half| half.towards(Rounded));
        assert!(towards[1] < glide.towards(Rounded) && glide.towards(Rounded) < towards[0]);
    }

    #[test]
    fn a_measured_glide_is_preferred_to_a_blend_of_its_halves() {
        assert!(shape("oʊ").towards(Pursed) < 0.05);
        assert!(shape("ʊ").towards(Pursed) > 0.3);
    }

    #[test]
    fn rest_pulls_the_mouth_back_from_a_shape() {
        let rounded = shape("w");
        let alone = settled(&[("w", 1.0)], 0.0);
        let against_rest = settled(&[("w", 1.0)], rounded.strength(Rounded));
        assert!((alone.weight(Rounded) - rounded.towards(Rounded)).abs() < 1e-6);
        assert!((against_rest.weight(Rounded) - rounded.towards(Rounded) / 2.0).abs() < 1e-6);
        assert_eq!(settled(&[], 0.2), Pose::default());
    }

    #[test]
    fn silence_pulls_every_target_to_rest() {
        let silence = MouthShape::silence();
        for target in SpeechTarget::ALL {
            assert_eq!(silence.towards(target), 0.0);
            assert!(silence.strength(target) > 0.0);
        }
    }

    #[test]
    fn markers_and_unknown_symbols_have_no_shape() {
        for not_a_sound in ["<pad>", "<s>", "</s>", "<unk>", "??", "1", ""] {
            assert_eq!(MouthShape::of_phoneme(not_a_sound), None, "{not_a_sound}");
        }
    }

    #[test]
    fn every_sound_is_listed_once() {
        let mut sounds: Vec<&str> = SHAPES_BY_SOUND
            .iter()
            .flat_map(|(sounds, _, _)| sounds.iter().copied())
            .collect();
        let listed = sounds.len();
        sounds.sort_unstable();
        sounds.dedup();
        assert_eq!(sounds.len(), listed);
    }
}
