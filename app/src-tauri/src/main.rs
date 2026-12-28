#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod steam;

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use studio::{Request, SpeechModel, Studio};
use tauri::ipc::Response;
use tauri::{Manager, State};

const GAME_DIRECTORY_VARIABLE: &str = "MX_GAME_DIR";
const SPEECH_MODEL_VARIABLE: &str = "MX_SPEECH_MODEL";
const SETTINGS_FILE_NAME: &str = "settings.json";

#[derive(Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Settings {
    game_folder: Option<PathBuf>,
}

struct Game {
    settings_file: PathBuf,
    folder: Option<PathBuf>,
    studio: Option<Arc<Studio>>,
}

impl Game {
    fn remembered_in(settings_file: PathBuf) -> Self {
        let chosen_earlier = std::fs::read(&settings_file)
            .ok()
            .and_then(|settings| serde_json::from_slice::<Settings>(&settings).ok())
            .and_then(|settings| settings.game_folder);
        let named_by_environment = || std::env::var_os(GAME_DIRECTORY_VARIABLE).map(PathBuf::from);
        Self {
            folder: chosen_earlier
                .or_else(named_by_environment)
                .or_else(steam::game_folder),
            studio: None,
            settings_file,
        }
    }

    /// Opened by the first request, so the window does not wait for the game's files to be read.
    fn studio(&mut self) -> Result<Arc<Studio>> {
        if let Some(studio) = &self.studio {
            return Ok(Arc::clone(studio));
        }
        let folder = self
            .folder
            .as_deref()
            .context("choose the game's folder first")?;
        let studio = Arc::new(studio_in(folder)?);
        self.studio = Some(Arc::clone(&studio));
        Ok(studio)
    }

    fn choose(&mut self, folder: PathBuf) -> Result<()> {
        let studio = Arc::new(studio_in(&folder)?);
        self.remember(&folder)?;
        self.studio = Some(studio);
        self.folder = Some(folder);
        Ok(())
    }

    fn remember(&self, folder: &Path) -> Result<()> {
        let settings = Settings {
            game_folder: Some(folder.to_owned()),
        };
        let unwritable = || format!("cannot write {}", self.settings_file.display());
        if let Some(directory) = self.settings_file.parent() {
            std::fs::create_dir_all(directory).with_context(unwritable)?;
        }
        std::fs::write(&self.settings_file, serde_json::to_vec_pretty(&settings)?)
            .with_context(unwritable)
    }
}

fn studio_in(game_folder: &Path) -> Result<Studio> {
    let speech_model = std::env::var_os(SPEECH_MODEL_VARIABLE)
        .map(|directory| SpeechModel::in_directory(Path::new(&directory)));
    Ok(Studio::open(game_folder, speech_model)?)
}

fn locked(game: &Mutex<Game>) -> MutexGuard<'_, Game> {
    game.lock().unwrap_or_else(PoisonError::into_inner)
}

fn described(error: impl Into<anyhow::Error>) -> String {
    format!("{:#}", error.into())
}

#[tauri::command(async)]
fn game_folder(game: State<'_, Mutex<Game>>) -> Option<PathBuf> {
    locked(&game).folder.clone()
}

#[tauri::command(async)]
fn steam_game_folder() -> Option<PathBuf> {
    steam::game_folder()
}

#[tauri::command(async)]
fn choose_game_folder(game: State<'_, Mutex<Game>>, folder: PathBuf) -> Result<(), String> {
    locked(&game).choose(folder).map_err(described)
}

#[tauri::command(async)]
fn answer(game: State<'_, Mutex<Game>>, request: Request) -> Result<Response, String> {
    let studio = locked(&game).studio().map_err(described)?;
    let packet = studio.answer(request).map_err(described)?;
    Ok(Response::new(packet.to_bytes()))
}

fn main() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            let settings_file = app.path().app_config_dir()?.join(SETTINGS_FILE_NAME);
            app.manage(Mutex::new(Game::remembered_in(settings_file)));
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            game_folder,
            steam_game_folder,
            choose_game_folder,
            answer
        ])
        .run(tauri::generate_context!())
        .expect("the app starts");
}
