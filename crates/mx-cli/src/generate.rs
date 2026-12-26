use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use studio::{AudioSource, LineInGame, PerformanceOptions, Platform, Studio};

use crate::{GameLocation, SpeechModelLocation};

pub enum Destination {
    File(PathBuf),
    ModFolder { folder: PathBuf, platform: Platform },
}

pub struct Generation<'a> {
    pub audio: &'a str,
    /// A game line animated again from its own audio stays that line when none is named.
    pub line: Option<LineInGame>,
    pub destination: Destination,
    pub actor: Option<&'a str>,
    pub options: PerformanceOptions,
}

pub fn run(
    generation: &Generation,
    game: &GameLocation,
    speech: &SpeechModelLocation,
) -> Result<()> {
    let studio = Studio::open(game.directory()?, speech.model())?;
    let audio = if Path::new(generation.audio).is_file() {
        AudioSource::File(PathBuf::from(generation.audio))
    } else {
        AudioSource::GameLine(generation.audio.to_owned())
    };
    let performance = match &generation.line {
        Some(line) => studio.perform_as(&audio, line, generation.actor, &generation.options)?,
        None => studio.perform(&audio, generation.actor, &generation.options)?,
    };
    println!(
        "{}: {} phonemes, {} curves for {}",
        performance.set_name,
        performance.phonemes.phonemes.len(),
        performance.curves.len(),
        performance.actor
    );

    match &generation.destination {
        Destination::File(file) => {
            std::fs::write(file, performance.anim_set()?.to_bytes()?)
                .with_context(|| format!("cannot write {}", file.display()))?;
        }
        Destination::ModFolder { folder, platform } => {
            let saved = performance.save_into(folder, *platform)?;
            println!("saved {}", saved.file.display());
            println!("  animation {}", saved.anim_set_path);
            println!("  plays with {}", saved.voice_path);
        }
    }
    Ok(())
}
