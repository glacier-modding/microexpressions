use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use rayon::prelude::*;
use rpkg_rs::resource::resource_info::ResourceInfo;
use rpkg_rs::resource::resource_package::ResourcePackage;
use rpkg_rs::resource::runtime_resource_id::RuntimeResourceID;

use crate::{Error, Result};

const PACKAGE_EXTENSION: &str = "rpkg";
const PACKAGE_DIRECTORIES_BELOW_AN_INSTALL: [&str; 4] = [
    "",
    "Runtime",
    "Contents/Resources",
    "Hitman WOA.app/Contents/Resources",
];

pub struct GameFiles {
    packages_in_mount_order: Vec<Arc<MountedPackage>>,
    newest_package_holding: HashMap<RuntimeResourceID, usize>,
}

struct MountedPackage {
    file_name: String,
    contents: ResourcePackage,
}

#[derive(Clone)]
pub struct PackagedResource {
    package: Arc<MountedPackage>,
    id: RuntimeResourceID,
}

impl GameFiles {
    pub fn mount(install_or_package_directory: &Path) -> Result<Self> {
        let package_paths = PACKAGE_DIRECTORIES_BELOW_AN_INSTALL
            .iter()
            .map(|below| packages_in(&install_or_package_directory.join(below)))
            .find(|package_paths| !package_paths.is_empty())
            .ok_or_else(|| Error::NoPackages(install_or_package_directory.to_owned()))?;

        let packages_in_mount_order: Vec<Arc<MountedPackage>> = package_paths
            .par_iter()
            .map(|path| MountedPackage::open(path).map(Arc::new))
            .collect::<Result<_>>()?;

        let mut newest_package_holding = HashMap::new();
        for (mount_position, package) in packages_in_mount_order.iter().enumerate() {
            for id in package.contents.resources().keys() {
                newest_package_holding.insert(*id, mount_position);
            }
        }
        Ok(Self {
            packages_in_mount_order,
            newest_package_holding,
        })
    }

    pub fn package_count(&self) -> usize {
        self.packages_in_mount_order.len()
    }

    /// Every stored copy, in mount order: a resource that patches replace appears once per package.
    pub fn resources_of_type(&self, resource_type: &str) -> Vec<PackagedResource> {
        self.packages_in_mount_order
            .iter()
            .flat_map(|package| {
                package
                    .contents
                    .resources()
                    .values()
                    .filter(|info| info.data_type() == resource_type)
                    .map(|info| PackagedResource {
                        package: Arc::clone(package),
                        id: *info.rrid(),
                    })
            })
            .collect()
    }

    pub fn latest_of_type(&self, resource_type: &str) -> Vec<PackagedResource> {
        let mut resources = self.resources_of_type(resource_type);
        resources.retain(|resource| {
            let newest_holder = self.newest_package_holding[&resource.id];
            Arc::ptr_eq(
                &resource.package,
                &self.packages_in_mount_order[newest_holder],
            )
        });
        resources
    }

    pub fn latest(&self, id: RuntimeResourceID) -> Option<PackagedResource> {
        let mount_position = *self.newest_package_holding.get(&id)?;
        Some(PackagedResource {
            package: Arc::clone(&self.packages_in_mount_order[mount_position]),
            id,
        })
    }

    pub fn latest_at_path(&self, resource_path: &str) -> Option<PackagedResource> {
        self.latest(crate::resource_id_of(resource_path))
    }
}

impl MountedPackage {
    fn open(path: &Path) -> Result<Self> {
        let file_name = path
            .file_name()
            .unwrap_or(path.as_os_str())
            .to_string_lossy()
            .into_owned();
        match ResourcePackage::from_file(path) {
            Ok(contents) => Ok(Self {
                file_name,
                contents,
            }),
            Err(source) => Err(Error::Package {
                package: file_name,
                source,
            }),
        }
    }
}

impl PackagedResource {
    pub fn id(&self) -> RuntimeResourceID {
        self.id
    }

    pub fn package_name(&self) -> &str {
        &self.package.file_name
    }

    pub fn resource_type(&self) -> String {
        self.info().data_type()
    }

    pub fn references(&self) -> Vec<RuntimeResourceID> {
        self.info()
            .references()
            .iter()
            .map(|(referenced_id, _)| *referenced_id)
            .collect()
    }

    pub fn read(&self) -> Result<Vec<u8>> {
        self.package
            .contents
            .read_resource(&self.id)
            .map_err(|source| Error::Package {
                package: self.package.file_name.clone(),
                source,
            })
    }

    fn info(&self) -> &ResourceInfo {
        &self.package.contents.resources()[&self.id]
    }
}

fn packages_in(directory: &Path) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(directory) else {
        return Vec::new();
    };
    let mut package_paths: Vec<PathBuf> = entries
        .filter_map(|entry| Some(entry.ok()?.path()))
        .filter(|path| {
            path.extension()
                .is_some_and(|extension| extension.eq_ignore_ascii_case(PACKAGE_EXTENSION))
        })
        .collect();
    package_paths.sort_by_cached_key(|path| {
        mount_order(&path.file_stem().unwrap_or_default().to_string_lossy())
    });
    package_paths
}

#[derive(Debug, PartialEq, Eq, PartialOrd, Ord)]
enum NamePart {
    Number(u64),
    Text(String),
}

/// Natural ordering puts `chunk2` before `chunk10`, and a chunk's base package before its patches.
fn mount_order(package_stem: &str) -> Vec<NamePart> {
    let lowercase_stem = package_stem.to_ascii_lowercase();
    lowercase_stem
        .as_bytes()
        .chunk_by(|earlier, later| earlier.is_ascii_digit() == later.is_ascii_digit())
        .map(|run| {
            let run = String::from_utf8_lossy(run).into_owned();
            run.parse().map_or(NamePart::Text(run), NamePart::Number)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn packages_mount_in_chunk_order_with_patches_after_their_base() {
        let mut stems = [
            "chunk10",
            "chunk1patch2",
            "chunk0patch1",
            "chunk2",
            "chunk1patch10",
            "chunk1",
            "chunk0",
        ];
        stems.sort_by_cached_key(|stem| mount_order(stem));

        assert_eq!(
            stems,
            [
                "chunk0",
                "chunk0patch1",
                "chunk1",
                "chunk1patch2",
                "chunk1patch10",
                "chunk2",
                "chunk10"
            ]
        );
    }

    #[test]
    fn a_directory_without_packages_is_reported() {
        let empty_directory = std::env::temp_dir();
        let missing = empty_directory.join("no-such-hitman-install");
        assert!(matches!(
            GameFiles::mount(&missing),
            Err(Error::NoPackages(_))
        ));
    }
}
