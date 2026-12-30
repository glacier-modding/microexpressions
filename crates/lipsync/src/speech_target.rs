/// The poses the game's actors blend between as they speak: nine of the mouth, then the throat
/// and the nostrils, which the game also moves by the sound being made.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SpeechTarget {
    Open,
    Wide,
    Rounded,
    LipsClosed,
    LipOnTeeth,
    Pursed,
    TongueBack,
    TongueOnRoof,
    TongueOnTeeth,
    AdamsApple,
    Nostrils,
}

impl SpeechTarget {
    pub const ALL: [Self; 11] = [
        Self::Open,
        Self::Wide,
        Self::Rounded,
        Self::LipsClosed,
        Self::LipOnTeeth,
        Self::Pursed,
        Self::TongueBack,
        Self::TongueOnRoof,
        Self::TongueOnTeeth,
        Self::AdamsApple,
        Self::Nostrils,
    ];

    pub fn curve_name(self) -> &'static str {
        match self {
            Self::Open => "open",
            Self::Wide => "wide",
            Self::Rounded => "W",
            Self::LipsClosed => "PBM",
            Self::LipOnTeeth => "FV",
            Self::Pursed => "ShCh",
            Self::TongueBack => "tBack",
            Self::TongueOnRoof => "tRoof",
            Self::TongueOnTeeth => "tTeeth",
            Self::AdamsApple => "Adams_Apple",
            Self::Nostrils => "Nostril_Dilate",
        }
    }
}
