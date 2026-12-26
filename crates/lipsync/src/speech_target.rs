/// The mouth poses the game's actors blend between while speaking.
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
}

impl SpeechTarget {
    pub const ALL: [Self; 9] = [
        Self::Open,
        Self::Wide,
        Self::Rounded,
        Self::LipsClosed,
        Self::LipOnTeeth,
        Self::Pursed,
        Self::TongueBack,
        Self::TongueOnRoof,
        Self::TongueOnTeeth,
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
        }
    }
}
