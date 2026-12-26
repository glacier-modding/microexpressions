use std::collections::BTreeMap;
use std::path::Path;

use anyhow::{Context, Result};
use fxarchive::{AnimKey, AnimSet, FaceFxResource};
use glacier::RuntimeResourceID;
use serde::Serialize;

use crate::GameLocation;

#[derive(Serialize)]
struct DecodedAnimSet<'a> {
    name: &'a str,
    owning_actor: &'a str,
    animations: Vec<DecodedAnim<'a>>,
}

#[derive(Serialize)]
struct DecodedAnim<'a> {
    name: &'a str,
    audio_asset_path: &'a str,
    start_time: f32,
    end_time: f32,
    frame_rate: f32,
    curves: BTreeMap<&'a str, Vec<AnimKey>>,
}

pub fn run(resource: &str, decode_curves: bool, game: &GameLocation) -> Result<()> {
    let archive = read_resource(resource, game)?;
    let parsed = FaceFxResource::from_bytes(&archive)
        .with_context(|| format!("{resource} is not a readable FaceFX archive"))?;
    let json = match &parsed {
        FaceFxResource::AnimSet(anim_set) if decode_curves => {
            serde_json::to_string_pretty(&decoded(anim_set))?
        }
        FaceFxResource::AnimSet(anim_set) => serde_json::to_string_pretty(anim_set)?,
        FaceFxResource::Actor(actor) => serde_json::to_string_pretty(actor)?,
    };
    println!("{json}");
    Ok(())
}

fn read_resource(resource: &str, game: &GameLocation) -> Result<Vec<u8>> {
    if Path::new(resource).is_file() {
        return std::fs::read(resource).with_context(|| format!("cannot read {resource}"));
    }
    let id = RuntimeResourceID::from_hex_string(resource)
        .ok()
        .with_context(|| format!("{resource} is neither a file nor a hexadecimal resource id"))?;
    let stored = game
        .files()?
        .latest(id)
        .with_context(|| format!("the game has no resource {id}"))?;
    Ok(stored.read()?)
}

fn decoded(anim_set: &AnimSet) -> DecodedAnimSet<'_> {
    DecodedAnimSet {
        name: &anim_set.name,
        owning_actor: &anim_set.owning_actor,
        animations: anim_set
            .animations()
            .map(|anim| DecodedAnim {
                name: &anim.name,
                audio_asset_path: &anim.audio_asset_path,
                start_time: anim.start_time,
                end_time: anim.end_time,
                frame_rate: anim.frame_rate,
                curves: anim
                    .curves
                    .iter()
                    .map(|curve| (curve.name.as_str(), curve.keys.clone()))
                    .chain(
                        anim.compressed_curves.iter().map(|curve| {
                            (curve.name.as_str(), curve.decoded_keys(anim.frame_rate))
                        }),
                    )
                    .collect(),
            })
            .collect(),
    }
}
