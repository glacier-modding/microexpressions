use std::path::{Path, PathBuf};

use fxarchive::{Anim, AnimCurve, AnimSet};
use glacier::{
    ANIM_SET_RESOURCE_TYPE, Platform, anim_set_path_for_audio, resource_id_of, voice_path_for_audio,
};
use lipsync::{PhonemeTrack, Speech};
use serde::{Deserialize, Serialize};

use crate::{Error, Result};

/// Where the files of the model that hears phonemes are kept.
#[derive(Clone, Debug, PartialEq)]
pub struct SpeechModel {
    pub network: PathBuf,
    pub vocabulary: PathBuf,
}

impl SpeechModel {
    pub fn in_directory(directory: &Path) -> Self {
        Self {
            network: directory.join("model.onnx"),
            vocabulary: directory.join("vocab.json"),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum AudioSource {
    /// An audio file on this machine.
    File(PathBuf),
    /// The voice audio of one of the game's lines, named by resource id or path.
    GameLine(String),
}

/// The line of the game a performance is saved as.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum LineInGame {
    /// A line the game already has, named by resource id or path.
    Replaced(String),
    /// A line the game does not have, as folders and a name: `mymod/guard/Greeting_001`.
    Added(String),
}

/// A performance written where a mod can ship it.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SavedLine {
    pub file: PathBuf,
    pub anim_set_path: String,
    /// The voice audio the game plays the animation with.
    pub voice_path: String,
}

pub(crate) struct SpokenAudio {
    pub set_name: String,
    pub animation_name: String,
    pub audio_source_path: String,
    pub usual_actor: Option<String>,
    pub speech: Speech,
    pub phonemes: PhonemeTrack,
}

/// A facial performance made for a piece of audio.
#[derive(Clone, Debug, PartialEq)]
pub struct Performance {
    pub set_name: String,
    pub animation_name: String,
    pub actor: String,
    pub audio_source_path: String,
    pub curves: Vec<AnimCurve>,
    pub phonemes: PhonemeTrack,
}

impl Performance {
    pub fn animation(&self) -> fxarchive::Result<Anim> {
        let mut anim = Anim::from_curves(&self.animation_name, &self.curves)?;
        anim.audio_asset_path = self.audio_source_path.clone();
        Ok(anim)
    }

    pub fn anim_set(&self) -> fxarchive::Result<AnimSet> {
        Ok(AnimSet::with_animation(
            &self.set_name,
            &self.actor,
            self.animation()?,
        ))
    }

    /// Writes the animation set into a folder, named by the id the game finds it under on the
    /// platform.
    pub fn save_into(&self, folder: &Path, platform: Platform) -> Result<SavedLine> {
        let (Some(anim_set_path), Some(voice_path)) = (
            anim_set_path_for_audio(&self.audio_source_path, platform),
            voice_path_for_audio(&self.audio_source_path, platform),
        ) else {
            return Err(Error::Invalid(format!(
                "{} is not a line of the game until it replaces one or is named as a new one",
                self.set_name
            )));
        };
        let file = folder.join(format!(
            "{}.{ANIM_SET_RESOURCE_TYPE}",
            resource_id_of(&anim_set_path).to_hex_string()
        ));
        let archive = self.anim_set()?.to_bytes()?;
        std::fs::create_dir_all(folder)
            .and_then(|()| std::fs::write(&file, archive))
            .map_err(|source| Error::Unwritable {
                path: file.clone(),
                source,
            })?;
        Ok(SavedLine {
            file,
            anim_set_path,
            voice_path,
        })
    }
}

#[cfg(test)]
mod tests {
    use fxarchive::AnimKey;

    use super::*;

    fn performance_for(audio_source_path: &str) -> Performance {
        Performance {
            set_name: "Greeting_001".to_owned(),
            animation_name: "greeting_001".to_owned(),
            actor: "BaseMale".to_owned(),
            audio_source_path: audio_source_path.to_owned(),
            curves: vec![AnimCurve {
                name: "open".to_owned(),
                keys: vec![AnimKey::flat(0.0, 0.0), AnimKey::flat(0.5, 1.0)],
            }],
            phonemes: PhonemeTrack {
                phonemes: Vec::new(),
            },
        }
    }

    #[test]
    fn a_line_is_saved_under_the_id_the_game_finds_it_by() {
        let folder = std::env::temp_dir().join(format!("mx-saved-line-{}", std::process::id()));
        let performance = performance_for(
            "X:\\Voices\\English(US)\\AI\\Abiatti\\Accdnt_Inv_ABIATTI_ABIATTI_001.wav",
        );

        let saved = performance.save_into(&folder, Platform::Pc).unwrap();
        let written = std::fs::read(&saved.file).unwrap();
        std::fs::remove_dir_all(&folder).unwrap();

        assert_eq!(saved.file, folder.join("007B8B12E304FDCD.FXAS"));
        assert_eq!(
            saved.voice_path,
            "[assembly:/sound/wwise/originals/voices/english(us)/ai/abiatti/accdnt_inv_abiatti_abiatti_001.wav].pc_wes"
        );
        assert_eq!(
            AnimSet::from_bytes(&written).unwrap(),
            performance.anim_set().unwrap()
        );
    }

    #[test]
    fn audio_that_is_no_line_of_the_game_yet_cannot_be_saved_for_it() {
        let saved = performance_for("").save_into(&std::env::temp_dir(), Platform::Pc);
        assert!(matches!(saved, Err(Error::Invalid(_))));
    }
}
