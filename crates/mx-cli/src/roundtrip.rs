use std::collections::BTreeMap;
use std::path::PathBuf;

use anyhow::{Result, bail};
use fxarchive::FaceFxResource;
use glacier::{ACTOR_RESOURCE_TYPE, ANIM_SET_RESOURCE_TYPE, PackagedResource};
use rayon::prelude::*;

use crate::GameLocation;

const EXAMPLES_SHOWN_PER_KIND_OF_FAILURE: usize = 3;

struct Failure {
    source: String,
    reason: String,
}

pub fn run(files: &[PathBuf], game: &GameLocation) -> Result<()> {
    let (checked, failures) = if files.is_empty() {
        check_game(game)?
    } else {
        check_files(files)
    };

    println!(
        "{} of {checked} FaceFX resources re-serialize completely",
        checked - failures.len()
    );
    if failures.is_empty() {
        return Ok(());
    }

    let mut failures_by_kind: BTreeMap<String, Vec<&Failure>> = BTreeMap::new();
    for failure in &failures {
        failures_by_kind
            .entry(without_numbers(&failure.reason))
            .or_default()
            .push(failure);
    }
    for (kind, failures_of_kind) in &failures_by_kind {
        println!("\n{} x {kind}", failures_of_kind.len());
        for failure in failures_of_kind
            .iter()
            .take(EXAMPLES_SHOWN_PER_KIND_OF_FAILURE)
        {
            println!("    {}: {}", failure.source, failure.reason);
        }
    }
    bail!("{} FaceFX resources did not round-trip", failures.len())
}

fn check_game(game: &GameLocation) -> Result<(usize, Vec<Failure>)> {
    let game_files = game.files()?;
    let mut resources: Vec<PackagedResource> = game_files.resources_of_type(ANIM_SET_RESOURCE_TYPE);
    resources.extend(game_files.resources_of_type(ACTOR_RESOURCE_TYPE));
    let failures = resources
        .par_iter()
        .filter_map(|resource| {
            let reason = match resource.read() {
                Ok(archive) => reason_for_failing(&archive)?,
                Err(error) => format!("cannot be extracted: {error}"),
            };
            Some(Failure {
                source: format!("{} in {}", resource.id(), resource.package_name()),
                reason,
            })
        })
        .collect();
    Ok((resources.len(), failures))
}

fn check_files(files: &[PathBuf]) -> (usize, Vec<Failure>) {
    let failures = files
        .par_iter()
        .filter_map(|file| {
            let reason = match std::fs::read(file) {
                Ok(archive) => reason_for_failing(&archive)?,
                Err(error) => format!("cannot be read: {error}"),
            };
            Some(Failure {
                source: file.display().to_string(),
                reason,
            })
        })
        .collect();
    (files.len(), failures)
}

fn reason_for_failing(original: &[u8]) -> Option<String> {
    let resource = match FaceFxResource::from_bytes(original) {
        Ok(resource) => resource,
        Err(error) => return Some(format!("unreadable: {error}")),
    };
    match resource.to_bytes() {
        Ok(rewritten) if rewritten == original => None,
        Ok(rewritten) => Some(difference_between(original, &rewritten)),
        Err(error) => Some(format!("unwritable: {error}")),
    }
}

fn difference_between(original: &[u8], rewritten: &[u8]) -> String {
    let first_difference = original
        .iter()
        .zip(rewritten)
        .position(|(original_byte, rewritten_byte)| original_byte != rewritten_byte)
        .unwrap_or(original.len().min(rewritten.len()));
    format!(
        "rewritten bytes differ from offset {first_difference} (original is {} bytes, rewritten is {})",
        original.len(),
        rewritten.len()
    )
}

fn without_numbers(reason: &str) -> String {
    reason
        .as_bytes()
        .chunk_by(|earlier, later| earlier.is_ascii_digit() == later.is_ascii_digit())
        .map(|run| {
            if run[0].is_ascii_digit() {
                "#".into()
            } else {
                String::from_utf8_lossy(run)
            }
        })
        .collect()
}
