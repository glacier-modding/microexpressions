use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};

use fxarchive::{Actor, Anim, AnimCurve, AnimSet, GAME_FRAME_RATE};
use glacier::{
    ACTOR_RESOURCE_TYPE, GameFiles, PackagedResource, Platform, RiggedModel, RuntimeResourceID,
    audio_source_path_for_line, is_voice, ogg_vorbis_from_voice, on_platform, voice_path_for_audio,
};
use lipsync::{PerformanceOptions, PhonemeRecognizer, PhonemeTrack, Speech, TimedPhoneme};
use preview::FaceRig;
use serde::{Deserialize, Serialize};

use crate::game_lines::GameLines;
use crate::head::{BASE_MALE_ACTOR, HEAD_PRESETS, HeadSummary, LoadedHead};
use crate::line::{
    AudioDescription, Curve, LineDescription, PhonemeDescription, PoseTrackDescription, curves_of,
};
use crate::packet::{Numbers, Packet};
use crate::performance::{
    AudioSource, LineInGame, Performance, SavedLine, SpeechModel, SpokenAudio,
};
use crate::{Error, Result};

pub struct Studio {
    files: GameFiles,
    platform: Platform,
    actors: Vec<Actor>,
    loaded_heads: Mutex<HashMap<String, Arc<LoadedHead>>>,
    speech_model: Option<SpeechModel>,
    recognizer: Mutex<Option<PhonemeRecognizer>>,
    last_heard: Mutex<Option<(AudioSource, Arc<SpokenAudio>)>>,
    game_lines: OnceLock<GameLines>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Summary {
    pub package_count: usize,
    pub heads: Vec<HeadSummary>,
}

/// One way of performing a piece of audio on a head.
#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Take {
    pub audio: AudioSource,
    pub head: String,
    pub articulation: f32,
    pub liveliness: f32,
    pub seed: u64,
}

impl Take {
    fn options(&self) -> PerformanceOptions {
        PerformanceOptions {
            articulation: self.articulation,
            liveliness: self.liveliness,
            seed: self.seed,
        }
    }
}

/// Everything the interface can ask for.
#[derive(Clone, Debug, Deserialize)]
#[serde(
    tag = "command",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum Request {
    Summary,
    Head {
        head: String,
    },
    /// `line` is a resource id, or a resource path written for any platform.
    GameLine {
        line: String,
        head: String,
    },
    /// The audio itself, in a format a browser plays.
    Audio {
        audio: AudioSource,
    },
    /// A new performance for a piece of audio, on the head's actor.
    Performance(Take),
    /// Saves a take as a line of the game, in a folder of a mod.
    Save {
        #[serde(flatten)]
        take: Take,
        line: LineInGame,
        platform: String,
        folder: PathBuf,
    },
    Poses {
        head: String,
        curves: Vec<Curve>,
        start_time: f32,
        end_time: f32,
    },
    /// Lines of the game that what has been typed so far could be naming.
    LineSuggestions {
        typed: String,
    },
}

impl Studio {
    pub fn answer(&self, request: Request) -> Result<Packet> {
        match request {
            Request::Summary => Ok(Packet::describing(&self.summary())),
            Request::Head { head } => self.head(&head),
            Request::GameLine { line, head } => self.game_line(&line, &head),
            Request::Audio { audio } => self.audio(&audio),
            Request::Performance(take) => {
                self.performance_line(&take.audio, &take.head, &take.options())
            }
            Request::Save {
                take,
                line,
                platform,
                folder,
            } => Ok(Packet::describing(&self.save_take(
                &take,
                &line,
                platform.parse()?,
                &folder,
            )?)),
            Request::Poses {
                head,
                curves,
                start_time,
                end_time,
            } => self.poses(&head, &curves, start_time, end_time),
            Request::LineSuggestions { typed } => {
                Ok(Packet::describing(&self.game_lines().like(&typed)))
            }
        }
    }

    pub fn open(game_directory: &Path, speech_model: Option<SpeechModel>) -> Result<Self> {
        let files = GameFiles::mount(game_directory)?;
        let actors = files
            .resources_of_type(ACTOR_RESOURCE_TYPE)
            .iter()
            .map(|resource| Ok(Actor::from_bytes(&resource.read()?)?))
            .collect::<Result<Vec<_>>>()?;
        let platform = Platform::ALL
            .into_iter()
            .find(|platform| {
                HEAD_PRESETS
                    .iter()
                    .any(|preset| resource_at(&files, preset.mesh_path, *platform).is_some())
            })
            .ok_or_else(|| Error::Invalid("no known head is installed".to_owned()))?;
        Ok(Self {
            files,
            platform,
            actors,
            loaded_heads: Mutex::default(),
            speech_model,
            recognizer: Mutex::default(),
            last_heard: Mutex::default(),
            game_lines: OnceLock::new(),
        })
    }

    pub fn summary(&self) -> Summary {
        let heads = HEAD_PRESETS
            .iter()
            .filter(|preset| resource_at(&self.files, preset.mesh_path, self.platform).is_some())
            .map(|preset| HeadSummary {
                key: preset.key.to_owned(),
                label: preset.label.to_owned(),
                actor: preset.actor.to_owned(),
            })
            .collect();
        Summary {
            package_count: self.files.package_count(),
            heads,
        }
    }

    pub fn head(&self, head_key: &str) -> Result<Packet> {
        Ok(self.loaded_head(head_key)?.packet())
    }

    pub fn game_line(&self, line: &str, head_key: &str) -> Result<Packet> {
        let anim_set = self.game_anim_set(line)?;
        self.line_packet(only_animation(&anim_set, line)?, &[], head_key)
    }

    pub fn performance_line(
        &self,
        audio: &AudioSource,
        head_key: &str,
        options: &PerformanceOptions,
    ) -> Result<Packet> {
        let actor = &self.loaded_head(head_key)?.actor;
        let performance = self.perform(audio, Some(actor), options)?;
        self.line_packet(
            &performance.animation()?,
            &performance.phonemes.phonemes,
            head_key,
        )
    }

    pub fn audio(&self, audio: &AudioSource) -> Result<Packet> {
        let mut numbers = Numbers::default();
        let description = AudioDescription {
            encoded: numbers.bytes(self.encoded(audio)?),
        };
        Ok(Packet::new(&description, numbers))
    }

    /// Without an actor named, a game line keeps its own and other audio gets the one most
    /// characters share.
    pub fn perform(
        &self,
        audio: &AudioSource,
        actor_name: Option<&str>,
        options: &PerformanceOptions,
    ) -> Result<Performance> {
        let spoken = self.heard(audio)?;
        let actor = self.actor(
            actor_name
                .or(spoken.usual_actor.as_deref())
                .unwrap_or(BASE_MALE_ACTOR),
        )?;
        let curves = lipsync::animate(&spoken.speech, &spoken.phonemes, options)
            .into_iter()
            .filter(|curve| actor.face_graph.index_of(&curve.name).is_some())
            .collect();
        Ok(Performance {
            set_name: spoken.set_name.clone(),
            animation_name: spoken.animation_name.clone(),
            actor: actor.name.clone(),
            audio_source_path: spoken.audio_source_path.clone(),
            curves,
            phonemes: spoken.phonemes.clone(),
        })
    }

    /// The performance named after a line of the game. One that replaces a line keeps that
    /// line's actor unless another is named.
    pub fn perform_as(
        &self,
        audio: &AudioSource,
        line: &LineInGame,
        actor_name: Option<&str>,
        options: &PerformanceOptions,
    ) -> Result<Performance> {
        match line {
            LineInGame::Replaced(replaced) => {
                let anim_set = self.game_anim_set(replaced)?;
                let anim = only_animation(&anim_set, replaced)?;
                let actor_name = actor_name.unwrap_or(&anim_set.owning_actor);
                Ok(Performance {
                    set_name: anim_set.name.clone(),
                    animation_name: anim.name.clone(),
                    audio_source_path: anim.audio_asset_path.clone(),
                    ..self.perform(audio, Some(actor_name), options)?
                })
            }
            LineInGame::Added(added) => {
                let audio_source_path = audio_source_path_for_line(added)
                    .ok_or_else(|| Error::Invalid(format!("{added:?} cannot name a line")))?;
                let name = added
                    .rsplit(['\\', '/'])
                    .map(str::trim)
                    .find(|name| !name.is_empty())
                    .unwrap_or_default();
                Ok(Performance {
                    animation_name: name.to_lowercase(),
                    set_name: name.to_owned(),
                    audio_source_path,
                    ..self.perform(audio, actor_name, options)?
                })
            }
        }
    }

    /// A line the game does not have is saved for the actor of the head it was watched on.
    fn save_take(
        &self,
        take: &Take,
        line: &LineInGame,
        platform: Platform,
        folder: &Path,
    ) -> Result<SavedLine> {
        let head = self.loaded_head(&take.head)?;
        let actor_name = match line {
            LineInGame::Replaced(_) => None,
            LineInGame::Added(_) => Some(head.actor.as_str()),
        };
        self.perform_as(&take.audio, line, actor_name, &take.options())?
            .save_into(folder, platform)
    }

    /// Listening takes far longer than animating, so the last audio heard is remembered.
    fn heard(&self, audio: &AudioSource) -> Result<Arc<SpokenAudio>> {
        let mut last_heard = self
            .last_heard
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if let Some((_, spoken)) = last_heard.as_ref().filter(|(heard, _)| heard == audio) {
            return Ok(Arc::clone(spoken));
        }
        let spoken = Arc::new(self.spoken(audio)?);
        *last_heard = Some((audio.clone(), Arc::clone(&spoken)));
        Ok(spoken)
    }

    fn spoken(&self, audio: &AudioSource) -> Result<SpokenAudio> {
        let speech = Speech::decode(self.encoded(audio)?)?;
        let phonemes = self.phonemes_in(&speech)?;
        match audio {
            AudioSource::File(path) => {
                let name = path
                    .file_stem()
                    .map(|stem| stem.to_string_lossy().into_owned())
                    .unwrap_or_default();
                Ok(SpokenAudio {
                    animation_name: name.to_lowercase(),
                    set_name: name,
                    audio_source_path: String::new(),
                    usual_actor: None,
                    speech,
                    phonemes,
                })
            }
            AudioSource::GameLine(line) => {
                let anim_set = self.game_anim_set(line)?;
                let anim = only_animation(&anim_set, line)?;
                Ok(SpokenAudio {
                    set_name: anim_set.name.clone(),
                    animation_name: anim.name.clone(),
                    audio_source_path: anim.audio_asset_path.clone(),
                    usual_actor: Some(anim_set.owning_actor.clone()),
                    speech,
                    phonemes,
                })
            }
        }
    }

    fn encoded(&self, audio: &AudioSource) -> Result<Vec<u8>> {
        match audio {
            AudioSource::File(path) => {
                let audio = std::fs::read(path).map_err(|source| Error::File {
                    path: path.clone(),
                    source,
                })?;
                if is_voice(&audio) {
                    Ok(ogg_vorbis_from_voice(&audio)?)
                } else {
                    Ok(audio)
                }
            }
            AudioSource::GameLine(line) => {
                let anim_set = self.game_anim_set(line)?;
                let audio_source_path = &only_animation(&anim_set, line)?.audio_asset_path;
                let voice_path = voice_path_for_audio(audio_source_path, self.platform)
                    .ok_or_else(|| {
                        Error::Invalid(format!("{line} does not say which audio it was made for"))
                    })?;
                let voice = self
                    .files
                    .latest_at_path(&voice_path)
                    .ok_or(Error::NotInstalled(voice_path))?;
                Ok(ogg_vorbis_from_voice(&voice.read()?)?)
            }
        }
    }

    fn phonemes_in(&self, speech: &Speech) -> Result<PhonemeTrack> {
        let mut recognizer = self
            .recognizer
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if recognizer.is_none() {
            let model = self.speech_model.as_ref().ok_or(Error::NoSpeechModel)?;
            *recognizer = Some(PhonemeRecognizer::load(&model.network, &model.vocabulary)?);
        }
        let scores = recognizer
            .as_mut()
            .ok_or(Error::NoSpeechModel)?
            .recognize(speech)?;
        Ok(PhonemeTrack::most_likely(&scores))
    }

    /// Reading every line takes seconds, so they are listed once, when first asked about.
    fn game_lines(&self) -> &GameLines {
        self.game_lines
            .get_or_init(|| GameLines::listing(&self.files, self.platform))
    }

    fn game_anim_set(&self, line: &str) -> Result<AnimSet> {
        let resource = self
            .resource_named(line)
            .ok_or_else(|| Error::NotInstalled(line.to_owned()))?;
        Ok(AnimSet::from_bytes(&resource.read()?)?)
    }

    fn line_packet(
        &self,
        anim: &Anim,
        phonemes: &[TimedPhoneme],
        head_key: &str,
    ) -> Result<Packet> {
        let curves = curves_of(anim);
        let mut numbers = Numbers::default();
        let poses = self.baked(
            head_key,
            &curves,
            anim.start_time,
            anim.end_time,
            &mut numbers,
        )?;
        let description = LineDescription {
            name: anim.name.clone(),
            start_time: anim.start_time,
            end_time: anim.end_time,
            audio_source_path: anim.audio_asset_path.clone(),
            curves,
            phonemes: phonemes.iter().map(PhonemeDescription::from).collect(),
            poses,
        };
        Ok(Packet::new(&description, numbers))
    }

    pub fn poses(
        &self,
        head_key: &str,
        curves: &[Curve],
        start_time: f32,
        end_time: f32,
    ) -> Result<Packet> {
        let mut numbers = Numbers::default();
        let poses = self.baked(head_key, curves, start_time, end_time, &mut numbers)?;
        Ok(Packet::new(&poses, numbers))
    }

    fn baked(
        &self,
        head_key: &str,
        curves: &[Curve],
        start_time: f32,
        end_time: f32,
        numbers: &mut Numbers,
    ) -> Result<PoseTrackDescription> {
        if !(start_time.is_finite() && end_time.is_finite() && start_time <= end_time) {
            return Err(Error::Invalid(format!(
                "a line cannot run from {start_time} to {end_time} seconds"
            )));
        }
        let head = self.loaded_head(head_key)?;
        let actor = self.actor(&head.actor)?;
        let curves: Vec<AnimCurve> = curves.iter().map(AnimCurve::from).collect();
        let track = FaceRig::new(actor, &head.rigged.rig).bake(
            &curves,
            start_time,
            end_time,
            GAME_FRAME_RATE,
        );
        Ok(PoseTrackDescription::storing(track, numbers))
    }

    fn actor(&self, name: &str) -> Result<&Actor> {
        self.actors
            .iter()
            .find(|actor| actor.name == name)
            .ok_or_else(|| Error::NotInstalled(format!("actor {name}")))
    }

    fn loaded_head(&self, head_key: &str) -> Result<Arc<LoadedHead>> {
        let mut loaded_heads = self
            .loaded_heads
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if let Some(head) = loaded_heads.get(head_key) {
            return Ok(Arc::clone(head));
        }
        let preset = HEAD_PRESETS
            .iter()
            .find(|preset| preset.key == head_key)
            .ok_or_else(|| Error::Invalid(format!("unknown head {head_key}")))?;
        let mesh = resource_at(&self.files, preset.mesh_path, self.platform)
            .ok_or_else(|| Error::NotInstalled(preset.mesh_path.to_owned()))?;
        let head = Arc::new(LoadedHead {
            actor: preset.actor.to_owned(),
            rigged: RiggedModel::load(&self.files, &mesh)?,
        });
        loaded_heads.insert(head_key.to_owned(), Arc::clone(&head));
        Ok(head)
    }

    fn resource_named(&self, id_or_path: &str) -> Option<PackagedResource> {
        if id_or_path.starts_with('[') {
            resource_at(&self.files, id_or_path, self.platform)
        } else {
            self.files
                .latest(RuntimeResourceID::from_hex_string(id_or_path).ok()?)
        }
    }
}

fn only_animation<'set>(anim_set: &'set AnimSet, line: &str) -> Result<&'set Anim> {
    anim_set
        .animations()
        .next()
        .ok_or_else(|| Error::Invalid(format!("{line} holds no animation")))
}

fn resource_at(
    files: &GameFiles,
    resource_path: &str,
    platform: Platform,
) -> Option<PackagedResource> {
    files.latest_at_path(&on_platform(resource_path, platform)?)
}
