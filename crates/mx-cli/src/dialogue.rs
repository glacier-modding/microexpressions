use std::path::Path;

use anyhow::Result;
use studio::{PerformanceOptions, Studio};

use crate::{GameLocation, SpeechModelLocation};

pub fn run(
    mod_folder: &Path,
    actor: Option<&str>,
    options: &PerformanceOptions,
    game: &GameLocation,
    speech: &SpeechModelLocation,
) -> Result<()> {
    let studio = Studio::open(game.directory()?, speech.model())?;
    let dialogue = studio.animate_dialogue(mod_folder, actor, options)?;

    let within_mod = |file: &Path| {
        file.strip_prefix(mod_folder)
            .unwrap_or(file)
            .display()
            .to_string()
    };
    for line in &dialogue.animated {
        println!(
            "{}: {} phonemes -> {}",
            within_mod(&line.dialogue_file),
            line.phoneme_count,
            within_mod(&line.anim_set_file)
        );
    }
    for line in &dialogue.left_alone {
        println!(
            "{}: left alone, {} ({})",
            within_mod(&line.dialogue_file),
            line.reason,
            line.voice_path
        );
    }
    println!(
        "{} lines animated, {} left alone",
        dialogue.animated.len(),
        dialogue.left_alone.len()
    );
    Ok(())
}
