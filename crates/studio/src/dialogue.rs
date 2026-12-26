use std::collections::HashMap;
use std::path::{Path, PathBuf};

use glacier::{VOICE_RESOURCE_TYPE, line_of_voice_path, platform_of, resource_id_of};
use lipsync::PerformanceOptions;
use serde::Serialize;
use serde_json::{Map, Value};

use crate::performance::{AudioSource, LineInGame};
use crate::studio::Studio;
use crate::{Error, Result};

const DIALOGUE_FILE_SUFFIX: &str = ".dlge.json";
const VOICE_KEY: &str = "wav";
const ANIMATION_KEY: &str = "anim";

/// A voiced line of a mod's dialogue that now has an animation of its own.
#[derive(Clone, Debug, PartialEq)]
pub struct AnimatedLine {
    pub dialogue_file: PathBuf,
    pub voice_path: String,
    pub anim_set_path: String,
    pub anim_set_file: PathBuf,
    pub phoneme_count: usize,
}

/// A voiced line left as it was, and why.
#[derive(Clone, Debug, PartialEq)]
pub struct LineLeftAlone {
    pub dialogue_file: PathBuf,
    pub voice_path: String,
    pub reason: String,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct AnimatedDialogue {
    pub animated: Vec<AnimatedLine>,
    pub left_alone: Vec<LineLeftAlone>,
}

impl Studio {
    /// Animates every voiced line in a mod folder's dialogue files from the voice file the mod
    /// ships for it. Each animation is saved beside its dialogue file, which is changed to play
    /// it.
    pub fn animate_dialogue(
        &self,
        mod_folder: &Path,
        actor_name: Option<&str>,
        options: &PerformanceOptions,
    ) -> Result<AnimatedDialogue> {
        let mod_files = files_under(mod_folder)?;
        let voice_files_by_id: HashMap<String, &PathBuf> = mod_files
            .iter()
            .filter(|file| has_extension(file, VOICE_RESOURCE_TYPE))
            .filter_map(|file| Some((file.file_stem()?.to_str()?.to_uppercase(), file)))
            .collect();

        let mut outcome = AnimatedDialogue::default();
        for dialogue_file in mod_files.iter().filter(|file| is_dialogue_file(file)) {
            let mut dialogue: Value = serde_json::from_slice(&read(dialogue_file)?)
                .map_err(|error| Error::Invalid(format!("{}: {error}", dialogue_file.display())))?;
            let mut voiced_lines = Vec::new();
            collect_voiced_lines(&mut dialogue, &mut voiced_lines);

            let animated_before = outcome.animated.len();
            for line in voiced_lines {
                let voice_path = line[VOICE_KEY].as_str().unwrap_or_default().to_owned();
                let voice_id = resource_id_of(&voice_path).to_hex_string();
                let animated = match (
                    line_of_voice_path(&voice_path),
                    platform_of(&voice_path),
                    voice_files_by_id.get(&voice_id),
                ) {
                    (Some(line_name), Some(platform), Some(voice_file)) => self
                        .perform_as(
                            &AudioSource::File((*voice_file).clone()),
                            &LineInGame::Added(line_name.to_owned()),
                            actor_name,
                            options,
                        )
                        .and_then(|performance| {
                            let folder = dialogue_file.parent().unwrap_or(mod_folder);
                            let saved = performance.save_into(folder, platform)?;
                            Ok(AnimatedLine {
                                dialogue_file: dialogue_file.clone(),
                                voice_path: voice_path.clone(),
                                anim_set_path: saved.anim_set_path,
                                anim_set_file: saved.file,
                                phoneme_count: performance.phonemes.phonemes.len(),
                            })
                        })
                        .map_err(|error| error.to_string()),
                    (_, _, None) => Err(format!(
                        "the mod has no voice file {voice_id}.{VOICE_RESOURCE_TYPE}"
                    )),
                    _ => Err("its voice is not kept in the game's voice folders".to_owned()),
                };
                match animated {
                    Ok(animated) => {
                        line.insert(
                            ANIMATION_KEY.to_owned(),
                            Value::String(animated.anim_set_path.clone()),
                        );
                        outcome.animated.push(animated);
                    }
                    Err(reason) => outcome.left_alone.push(LineLeftAlone {
                        dialogue_file: dialogue_file.clone(),
                        voice_path,
                        reason,
                    }),
                }
            }
            if outcome.animated.len() > animated_before {
                std::fs::write(dialogue_file, as_written_by_mod_tools(&dialogue)).map_err(
                    |source| Error::Unwritable {
                        path: dialogue_file.clone(),
                        source,
                    },
                )?;
            }
        }
        Ok(outcome)
    }
}

/// Every line of a dialogue file that names a voice, however deep its containers nest.
fn collect_voiced_lines<'dialogue>(
    node: &'dialogue mut Value,
    voiced_lines: &mut Vec<&'dialogue mut Map<String, Value>>,
) {
    match node {
        Value::Object(object) => {
            if object.get(VOICE_KEY).is_some_and(Value::is_string) {
                voiced_lines.push(object);
            } else {
                for child in object.values_mut() {
                    collect_voiced_lines(child, voiced_lines);
                }
            }
        }
        Value::Array(children) => {
            for child in children {
                collect_voiced_lines(child, voiced_lines);
            }
        }
        _ => {}
    }
}

/// Tab-indented with a final newline, so a file changes only where its content did.
fn as_written_by_mod_tools(dialogue: &Value) -> Vec<u8> {
    let mut text = Vec::new();
    let formatter = serde_json::ser::PrettyFormatter::with_indent(b"\t");
    dialogue
        .serialize(&mut serde_json::Serializer::with_formatter(
            &mut text, formatter,
        ))
        .expect("JSON read from a file can be written back");
    text.push(b'\n');
    text
}

fn is_dialogue_file(file: &Path) -> bool {
    file.file_name()
        .and_then(|name| name.to_str())
        .is_some_and(|name| name.to_lowercase().ends_with(DIALOGUE_FILE_SUFFIX))
}

fn has_extension(file: &Path, extension: &str) -> bool {
    file.extension()
        .is_some_and(|found| found.eq_ignore_ascii_case(extension))
}

fn files_under(folder: &Path) -> Result<Vec<PathBuf>> {
    let unreadable = |source| Error::File {
        path: folder.to_owned(),
        source,
    };
    let mut files = Vec::new();
    let mut entries: Vec<PathBuf> = std::fs::read_dir(folder)
        .map_err(unreadable)?
        .map(|entry| entry.map(|entry| entry.path()))
        .collect::<std::io::Result<_>>()
        .map_err(unreadable)?;
    entries.sort();
    for entry in entries {
        if entry.is_dir() {
            files.extend(files_under(&entry)?);
        } else {
            files.push(entry);
        }
    }
    Ok(files)
}

fn read(file: &Path) -> Result<Vec<u8>> {
    std::fs::read(file).map_err(|source| Error::File {
        path: file.to_owned(),
        source,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const DIALOGUE: &str = "{\n\t\"id\": \"[assembly:/a.sweetdialogitem].pc_dialogevent\",\n\t\"root\": {\n\t\t\"type\": \"Random\",\n\t\t\"containers\": [\n\t\t\t{\n\t\t\t\t\"type\": \"WavFile\",\n\t\t\t\t\"languages\": {\n\t\t\t\t\t\"en\": {\n\t\t\t\t\t\t\"wav\": \"[assembly:/sound/wwise/originals/voices/mymod/hello_001.wav].pc_wes\",\n\t\t\t\t\t\t\"anim\": \"[assembly:/borrowed.animset].pc_animset\",\n\t\t\t\t\t\t\"subtitles\": \"//(0,2.1)\\\\\\\\Hello, sir.\"\n\t\t\t\t\t},\n\t\t\t\t\t\"fr\": \"Bonjour, monsieur. Ça va ?\"\n\t\t\t\t}\n\t\t\t},\n\t\t\t{\n\t\t\t\t\"type\": \"WavFile\",\n\t\t\t\t\"languages\": {\n\t\t\t\t\t\"en\": {\n\t\t\t\t\t\t\"wav\": \"00ECB0BFE8254183\"\n\t\t\t\t\t}\n\t\t\t\t}\n\t\t\t}\n\t\t]\n\t}\n}\n";

    #[test]
    fn every_line_with_a_voice_is_found_inside_its_containers() {
        let mut dialogue: Value = serde_json::from_str(DIALOGUE).unwrap();
        let mut voiced_lines = Vec::new();
        collect_voiced_lines(&mut dialogue, &mut voiced_lines);

        let voices: Vec<&str> = voiced_lines
            .iter()
            .map(|line| line[VOICE_KEY].as_str().unwrap())
            .collect();
        assert_eq!(
            voices,
            [
                "[assembly:/sound/wwise/originals/voices/mymod/hello_001.wav].pc_wes",
                "00ECB0BFE8254183"
            ]
        );
    }

    #[test]
    fn an_untouched_dialogue_file_is_written_back_byte_for_byte() {
        let dialogue: Value = serde_json::from_str(DIALOGUE).unwrap();
        assert_eq!(as_written_by_mod_tools(&dialogue), DIALOGUE.as_bytes());
    }

    #[test]
    fn dialogue_files_are_told_from_other_json() {
        assert!(is_dialogue_file(Path::new(
            "mod/content/Hello_001.DLGE.json"
        )));
        assert!(!is_dialogue_file(Path::new(
            "mod/content/scene.entity.json"
        )));
    }
}
