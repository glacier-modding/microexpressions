use crate::speech_target::SpeechTarget::{self, *};

/// How far each speech target is blended in while a sound is made.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct MouthShape {
    weights: [f32; SpeechTarget::ALL.len()],
}

type Weights = &'static [(SpeechTarget, f32)];

/// Sounds in IPA beside the shape the game's own lines pull the mouth towards for them.
#[rustfmt::skip]
const SHAPES_BY_SOUND: &[(&[&str], Weights)] = &[
    (&["p", "b", "m", "ɸ", "β"], &[(LipsClosed, 0.86), (TongueOnRoof, 0.13), (Wide, 0.11)]),
    (&["f", "v", "ʋ"], &[(LipOnTeeth, 0.75), (Wide, 0.15), (TongueOnRoof, 0.10)]),
    (&["θ", "ð"], &[(TongueOnTeeth, 1.00), (Open, 0.45), (Wide, 0.26)]),
    (&["t", "d", "n", "l", "ɾ", "ŋ", "ɲ", "ɳ", "ɴ", "N", "ʈ", "ɖ", "ɭ", "ɫ", "ɬ"], &[(TongueOnRoof, 0.80), (Open, 0.38), (Wide, 0.24)]),
    (&["s", "z"], &[(Wide, 0.51), (TongueOnRoof, 0.42), (Open, 0.25)]),
    (&["ʃ", "ʒ", "tʃ", "dʒ", "ɕ", "ʑ", "tɕ", "dʑ", "ʂ", "ʐ", "S", "Z", "tS", "dZ"], &[(Pursed, 0.98), (TongueOnRoof, 0.56), (Open, 0.09)]),
    (&["k", "ɡ", "x", "ɣ", "q", "χ", "c", "ɟ", "ʁ", "X"], &[(TongueBack, 0.87), (Open, 0.30), (Wide, 0.23), (TongueOnRoof, 0.14)]),
    (&["h", "ʔ", "ħ", "ʕ"], &[(Wide, 0.26), (Open, 0.25), (TongueOnRoof, 0.15)]),
    (&["ɹ", "ɻ"], &[(Rounded, 0.57), (TongueOnRoof, 0.41), (Wide, 0.15), (Open, 0.11)]),
    (&["r", "ɽ"], &[(TongueOnRoof, 0.53), (Open, 0.32), (Wide, 0.28), (Rounded, 0.14), (TongueBack, 0.12)]),
    (&["w"], &[(Rounded, 1.00)]),
    (&["j", "ʝ", "ç", "ʎ"], &[(TongueOnRoof, 0.37), (Wide, 0.14), (Pursed, 0.12)]),

    (&["i"], &[(Wide, 1.00), (Open, 0.39), (TongueOnRoof, 0.30)]),
    (&["ɪ", "ᵻ", "ɨ"], &[(Wide, 0.77), (Open, 0.48), (TongueBack, 0.39), (TongueOnRoof, 0.15)]),
    (&["e", "ɛ"], &[(Wide, 0.73), (Open, 0.50), (TongueBack, 0.42), (TongueOnRoof, 0.09)]),
    (&["æ"], &[(Wide, 0.71), (Open, 0.51), (TongueBack, 0.41), (TongueOnRoof, 0.09)]),
    (&["a", "ä"], &[(Wide, 0.42), (Open, 0.35), (TongueBack, 0.21)]),
    (&["ə", "ɐ", "ʌ", "ɯ", "ɤ"], &[(Wide, 0.69), (TongueBack, 0.40), (Open, 0.38), (TongueOnRoof, 0.15)]),
    (&["ɚ", "ɝ", "ɜː"], &[(Pursed, 0.53), (TongueOnRoof, 0.42), (Open, 0.41), (Wide, 0.17), (TongueBack, 0.10)]),
    (&["ɑ"], &[(Open, 0.48), (Wide, 0.12), (TongueBack, 0.08)]),
    (&["ɔ", "ɒ"], &[(Open, 0.47), (Rounded, 0.17), (TongueOnRoof, 0.14)]),
    (&["o"], &[(Rounded, 0.50), (Open, 0.41), (TongueOnRoof, 0.22)]),
    (&["u", "ũ", "ʉ", "y", "ø", "œ", "ɵ"], &[(Rounded, 0.54), (Open, 0.40), (TongueOnRoof, 0.36), (Pursed, 0.10)]),
    (&["ʊ"], &[(Pursed, 0.82), (Open, 0.40), (TongueOnRoof, 0.23), (Rounded, 0.13), (TongueBack, 0.12)]),
    (&["aɪ"], &[(Wide, 0.88), (Open, 0.54), (TongueBack, 0.33), (TongueOnRoof, 0.08)]),
    (&["eɪ"], &[(Open, 0.44), (Wide, 0.38), (TongueOnRoof, 0.36)]),
    (&["oʊ"], &[(Rounded, 0.59), (Open, 0.42), (TongueOnRoof, 0.35)]),
    (&["aʊ"], &[(Open, 0.54), (Wide, 0.43), (Pursed, 0.29), (TongueBack, 0.28), (Rounded, 0.17)]),
];

/// What the game's own lines do for a voiced sound that is not speech, such as a grunt.
const WORDLESS: Weights = &[(Wide, 0.60), (Open, 0.50)];

impl MouthShape {
    pub fn weight(&self, target: SpeechTarget) -> f32 {
        self.weights[target as usize]
    }

    pub(crate) fn wordless() -> Self {
        Self::weighing(WORDLESS)
    }

    pub(crate) fn relaxed_to(mut self, fraction: f32) -> Self {
        self.weights
            .iter_mut()
            .for_each(|weight| *weight *= fraction);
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
        let (_, weights) = SHAPES_BY_SOUND
            .iter()
            .find(|(sounds, _)| sounds.contains(&sound))?;
        Some(Self::weighing(weights))
    }

    fn weighing(weights: Weights) -> Self {
        let mut shape = Self::default();
        for (target, weight) in weights {
            shape.weights[*target as usize] = *weight;
        }
        shape
    }

    fn of_symbol(symbol: char) -> Option<Self> {
        Self::of_sound(symbol.encode_utf8(&mut [0; 4]))
    }

    fn blend(shapes: impl Iterator<Item = Self>) -> Option<Self> {
        let mut shapes = shapes.map(|shape| (shape, 1.0)).peekable();
        shapes.peek()?;
        Some(Self::pulled_between(shapes, 0.0))
    }

    /// Where the mouth settles when each shape pulls on it with its own strength and rest pulls
    /// back.
    pub(crate) fn pulled_between(
        pulls: impl Iterator<Item = (Self, f32)>,
        pull_of_rest: f32,
    ) -> Self {
        let mut settled = Self::default();
        let mut all_pulls = pull_of_rest;
        for (shape, pull) in pulls {
            all_pulls += pull;
            for (weight, pulled_towards) in settled.weights.iter_mut().zip(shape.weights) {
                *weight += pulled_towards * pull;
            }
        }
        if all_pulls > 0.0 {
            settled
                .weights
                .iter_mut()
                .for_each(|weight| *weight /= all_pulls);
        }
        settled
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

    #[test]
    fn lips_meet_for_p_b_and_m() {
        for phoneme in ["p", "b", "m"] {
            assert!(shape(phoneme).weight(LipsClosed) > 0.5);
            assert_eq!(shape(phoneme).weight(Open), 0.0);
        }
        assert_eq!(shape("a").weight(LipsClosed), 0.0);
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
        assert_eq!(
            glide.weight(Open),
            (shape("ɔ").weight(Open) + shape("ɪ").weight(Open)) / 2.0
        );
        assert_eq!(glide.weight(Rounded), shape("ɔ").weight(Rounded) / 2.0);
    }

    #[test]
    fn a_measured_glide_is_preferred_to_a_blend_of_its_halves() {
        assert_eq!(shape("oʊ").weight(Pursed), 0.0);
        assert!(shape("ʊ").weight(Pursed) > 0.0);
    }

    #[test]
    fn rest_pulls_the_mouth_back_from_a_shape() {
        let alone = MouthShape::pulled_between([(shape("w"), 1.0)].into_iter(), 0.0);
        let against_rest = MouthShape::pulled_between([(shape("w"), 1.0)].into_iter(), 1.0);
        assert_eq!(alone, shape("w"));
        assert_eq!(
            against_rest.weight(Rounded),
            shape("w").weight(Rounded) / 2.0
        );
        assert_eq!(
            MouthShape::pulled_between(std::iter::empty(), 0.2),
            MouthShape::default()
        );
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
            .flat_map(|(sounds, _)| sounds.iter().copied())
            .collect();
        let listed = sounds.len();
        sounds.sort_unstable();
        sounds.dedup();
        assert_eq!(sounds.len(), listed);
    }
}
