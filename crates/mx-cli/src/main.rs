mod dialogue;
mod dump;
mod generate;
mod roundtrip;
mod serve;

use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use clap::{Args, Parser, Subcommand};
use glacier::GameFiles;
use studio::{LineInGame, PerformanceOptions, Platform, SpeechModel};

#[derive(Parser)]
#[command(name = "mx", about = "Inspect and verify Hitman FaceFX resources")]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Print an animation set or actor as JSON
    Dump {
        /// A file on disk, or the 16-digit hexadecimal id of a resource in the game
        resource: String,

        /// Show compressed curves as time/value keys instead of their stored encoding
        #[arg(long)]
        decode_curves: bool,

        #[command(flatten)]
        game: GameLocation,
    },

    /// Re-serialize FaceFX resources and compare the result with the original bytes
    Roundtrip {
        /// Files to check. blank = everything
        files: Vec<PathBuf>,

        #[command(flatten)]
        game: GameLocation,
    },

    /// Animate a face for a piece of speech and save it as an animation set
    Generate {
        /// An audio file, or the id of a line in the game to animate again from its own audio
        audio: String,

        /// A file to write the animation set to
        #[arg(long, short, required_unless_present = "into")]
        output: Option<PathBuf>,

        /// A folder of a mod to save into, under the id the game finds the line by
        #[arg(long, value_name = "FOLDER", conflicts_with = "output")]
        into: Option<PathBuf>,

        /// The line of the game this animation takes the place of, by id or path
        #[arg(long, value_name = "LINE", conflicts_with = "new_line")]
        replaces: Option<String>,

        /// Folders and a name for a line the game does not have, such as mymod/guard/Greeting_001
        #[arg(long, value_name = "NAME")]
        new_line: Option<String>,

        /// The platform --into names the file for: pc or macos
        #[arg(long, default_value = "pc")]
        platform: Platform,

        /// The actor the animation is for
        #[arg(long)]
        actor: Option<String>,

        #[command(flatten)]
        performance: PerformanceChoices,

        #[command(flatten)]
        game: GameLocation,

        #[command(flatten)]
        speech: SpeechModelLocation,
    },

    /// Animate every voiced line of a mod's dialogue files from the voice files the mod ships
    Dialogue {
        /// A mod folder holding .dlge.json files and the .WWES voice files they name
        mod_folder: PathBuf,

        /// The actor the lines are spoken by; the one most characters share when omitted
        #[arg(long)]
        actor: Option<String>,

        #[command(flatten)]
        performance: PerformanceChoices,

        #[command(flatten)]
        game: GameLocation,

        #[command(flatten)]
        speech: SpeechModelLocation,
    },

    /// Answer the editor interface's requests over HTTP on this machine
    Serve {
        #[arg(long, default_value_t = 8717)]
        port: u16,

        #[command(flatten)]
        game: GameLocation,

        #[command(flatten)]
        speech: SpeechModelLocation,
    },
}

#[derive(Args)]
struct GameLocation {
    /// The game's install folder, app bundle, or the folder holding its .rpkg files
    #[arg(long = "game", env = "MX_GAME_DIR", value_name = "DIRECTORY")]
    directory: Option<PathBuf>,
}

impl GameLocation {
    fn directory(&self) -> Result<&Path> {
        self.directory
            .as_deref()
            .context("pass --game or set MX_GAME_DIR to read from the game")
    }

    fn files(&self) -> Result<GameFiles> {
        Ok(GameFiles::mount(self.directory()?)?)
    }
}

#[derive(Args)]
struct PerformanceChoices {
    /// How fully the mouth forms each sound; 1 moves it as far as the game's own lines do
    #[arg(long, default_value_t = 1.0)]
    articulation: f32,

    /// How much the head and face move besides the mouth, from 0 for not at all
    #[arg(long, default_value_t = 1.0)]
    liveliness: f32,

    /// Another seed gives different head and eye movement for the same audio
    #[arg(long, default_value_t = 0)]
    seed: u64,
}

impl PerformanceChoices {
    fn options(&self) -> PerformanceOptions {
        PerformanceOptions {
            articulation: self.articulation,
            liveliness: self.liveliness,
            seed: self.seed,
        }
    }
}

#[derive(Args)]
struct SpeechModelLocation {
    /// The folder holding the speech model's model.onnx and vocab.json
    #[arg(
        long = "speech-model",
        env = "MX_SPEECH_MODEL",
        value_name = "DIRECTORY"
    )]
    model_directory: Option<PathBuf>,
}

impl SpeechModelLocation {
    fn model(&self) -> Option<SpeechModel> {
        self.model_directory
            .as_deref()
            .map(SpeechModel::in_directory)
    }
}

fn main() -> Result<()> {
    match Cli::parse().command {
        Command::Dump {
            resource,
            decode_curves,
            game,
        } => dump::run(&resource, decode_curves, &game),
        Command::Roundtrip { files, game } => roundtrip::run(&files, &game),
        Command::Generate {
            audio,
            output,
            into,
            replaces,
            new_line,
            platform,
            actor,
            performance,
            game,
            speech,
        } => generate::run(
            &generate::Generation {
                audio: &audio,
                line: replaces
                    .map(LineInGame::Replaced)
                    .or(new_line.map(LineInGame::Added)),
                destination: match (output, into) {
                    (Some(file), _) => generate::Destination::File(file),
                    (None, Some(folder)) => generate::Destination::ModFolder { folder, platform },
                    (None, None) => unreachable!("the arguments require one or the other"),
                },
                actor: actor.as_deref(),
                options: performance.options(),
            },
            &game,
            &speech,
        ),
        Command::Dialogue {
            mod_folder,
            actor,
            performance,
            game,
            speech,
        } => dialogue::run(
            &mod_folder,
            actor.as_deref(),
            &performance.options(),
            &game,
            &speech,
        ),
        Command::Serve { port, game, speech } => serve::run(&game, &speech, port),
    }
}
