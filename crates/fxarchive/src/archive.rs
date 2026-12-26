use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fmt::Display;

use binary::{Reader, Writer};
use serde::Serialize;

use crate::avl::{AvlTree, NodeId, SerializedNode};
use crate::error::{Error, Result};
use crate::latin1;

const NULL_OBJECT_ID: u32 = u32::MAX;
const LITTLE_ENDIAN_MAGIC: [u8; 4] = *b"FACE";
const SDK_VERSION: u32 = 2150;
const FILE_FORMAT_VERSION: u32 = 12;
const DIRECTORY_VERSION: u16 = 2;
const CLASS_TABLE_BIN_COUNT: u32 = 1 << 7;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Class {
    pub name: &'static str,
    pub version: u16,
}

pub(crate) mod class {
    use super::Class;

    pub const OBJECT: Class = Class {
        name: "FxObject",
        version: 0,
    };
    pub const NAMED_OBJECT: Class = Class {
        name: "FxNamedObject",
        version: 0,
    };
    pub const NAME: Class = Class {
        name: "FxName",
        version: 1,
    };
    pub const ANIM_SET: Class = Class {
        name: "FxAnimSet",
        version: 1,
    };
    pub const ANIM_GROUP: Class = Class {
        name: "FxAnimGroup",
        version: 1,
    };
    pub const ANIM: Class = Class {
        name: "FxAnim",
        version: 10,
    };
    pub const ANIM_CURVE: Class = Class {
        name: "FxAnimCurve",
        version: 3,
    };
    pub const COMPRESSED_ANIM_CURVE: Class = Class {
        name: "FxCompressedAnimCurve",
        version: 0,
    };
    pub const EVENT: Class = Class {
        name: "FxEvent",
        version: 3,
    };
    pub const EVENT_LIST: Class = Class {
        name: "FxEventList",
        version: 3,
    };
    pub const EVENT_TEMPLATE: Class = Class {
        name: "FxEventTemplate",
        version: 2,
    };
    pub const PHON_WORD_LIST: Class = Class {
        name: "FxPhonWordList",
        version: 4,
    };
    pub const ACTOR: Class = Class {
        name: "FxActor",
        version: 5,
    };
    pub const MASTER_BONE_LIST: Class = Class {
        name: "FxMasterBoneList",
        version: 7,
    };
    pub const BONE: Class = Class {
        name: "FxBone",
        version: 0,
    };
    pub const COMPILED_FACE_GRAPH: Class = Class {
        name: "FxCompiledFaceGraph",
        version: 5,
    };
    pub const USER_PROPERTY: Class = Class {
        name: "FxFaceGraphNodeUserProperty",
        version: 0,
    };
    pub const PHONEME_MAP: Class = Class {
        name: "FxPhonemeMap",
        version: 2,
    };
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Licensee {
    pub name: String,
    pub project: String,
    pub version: u32,
}

impl Licensee {
    pub fn io_interactive() -> Self {
        Self {
            name: "IO Interactive".to_owned(),
            project: "PRO".to_owned(),
            version: 1000,
        }
    }
}

#[derive(Debug, PartialEq)]
pub(crate) struct HashTable<V> {
    bin_count: u32,
    bins: BTreeMap<u32, AvlTree<String, V>>,
}

impl<V> HashTable<V> {
    pub fn new(bin_count: u32) -> Self {
        Self {
            bin_count,
            bins: BTreeMap::new(),
        }
    }

    pub fn insert(&mut self, key: &str, value: V) {
        self.bins
            .entry(self.bin_of(key))
            .or_default()
            .insert(key.to_owned(), value);
    }

    fn bin_of(&self, key: &str) -> u32 {
        let djb2 = key.chars().fold(5381u32, |hash, character| {
            hash.wrapping_mul(33).wrapping_add(character as u32)
        });
        djb2 % self.bin_count
    }

    fn len(&self) -> usize {
        self.bins.values().map(AvlTree::len).sum()
    }

    fn entries(&self) -> impl Iterator<Item = (&String, &V)> {
        self.bins.values().flat_map(AvlTree::iter)
    }
}

fn names_by_id(names: &[String]) -> AvlTree<u32, String> {
    (0u32..).zip(names.iter().cloned()).collect()
}

fn ids_by_name(names: &[String]) -> AvlTree<String, u32> {
    names.iter().cloned().zip(0u32..).collect()
}

fn count_as_u32(count: usize) -> u32 {
    u32::try_from(count).expect("archive collections hold fewer than 2^32 items")
}

fn expect_supported<T: PartialEq + Display>(
    what: &'static str,
    found: T,
    expected: T,
) -> Result<()> {
    if found == expected {
        return Ok(());
    }
    Err(Error::Unsupported {
        what,
        found: found.to_string(),
        expected: expected.to_string(),
    })
}

pub(crate) struct ArchiveReader<'a> {
    bytes: Reader<'a>,
    licensee: Licensee,
    class_versions: BTreeMap<String, u16>,
    classes_encountered: BTreeSet<&'static str>,
    names: Vec<String>,
    names_introduced: usize,
    next_object_id: u32,
}

impl<'a> ArchiveReader<'a> {
    fn open(archive: &'a [u8]) -> Result<Self> {
        let mut bytes = Reader::new(archive);
        let licensee = read_header(&mut bytes)?;
        let mut reader = Self {
            bytes,
            licensee,
            class_versions: BTreeMap::new(),
            classes_encountered: BTreeSet::new(),
            names: Vec::new(),
            names_introduced: 0,
            next_object_id: 0,
        };
        reader.class_versions = reader.read_class_table()?;
        reader.names = reader.read_name_table()?;
        Ok(reader)
    }

    pub fn licensee(&self) -> &Licensee {
        &self.licensee
    }

    pub fn declares(&self, class: Class) -> bool {
        self.class_versions.contains_key(class.name)
    }

    fn finish(self) -> Result<()> {
        if self.bytes.remaining() > 0 {
            return Err(Error::TrailingBytes(self.bytes.remaining()));
        }
        if self.names_introduced != self.names.len() {
            return Err(self.malformed("the directory lists names the archive never uses"));
        }
        let unused_classes: Vec<&String> = self
            .class_versions
            .keys()
            .filter(|name| !self.classes_encountered.contains(name.as_str()))
            .collect();
        if !unused_classes.is_empty() {
            return Err(self.malformed(format!(
                "the directory lists classes the archive never uses: {unused_classes:?}"
            )));
        }
        Ok(())
    }

    pub fn offset(&self) -> usize {
        self.bytes.offset()
    }

    pub fn malformed(&self, reason: impl Into<String>) -> Error {
        self.malformed_at(self.offset(), reason)
    }

    pub fn malformed_at(&self, offset: usize, reason: impl Into<String>) -> Error {
        Error::Malformed {
            offset,
            reason: reason.into(),
        }
    }

    pub fn read_bytes(&mut self, length: usize) -> Result<&'a [u8]> {
        Ok(self.bytes.take(length)?)
    }

    pub fn read_u16(&mut self) -> Result<u16> {
        Ok(self.bytes.u16()?)
    }

    pub fn read_u32(&mut self) -> Result<u32> {
        Ok(self.bytes.u32()?)
    }

    pub fn read_i32(&mut self) -> Result<i32> {
        Ok(self.bytes.i32()?)
    }

    pub fn read_f32(&mut self) -> Result<f32> {
        Ok(self.bytes.f32()?)
    }

    pub fn read_bool(&mut self) -> Result<bool> {
        match self.read_u32()? {
            0 => Ok(false),
            1 => Ok(true),
            other => Err(self.malformed(format!("{other} is not a boolean"))),
        }
    }

    pub fn read_optional_u32(&mut self) -> Result<Option<u32>> {
        Ok(Some(self.read_u32()?).filter(|&value| value != NULL_OBJECT_ID))
    }

    pub fn read_length(&mut self) -> Result<usize> {
        let length = self.read_u32()? as usize;
        if length > self.bytes.remaining() {
            return Err(self.malformed(format!(
                "a length of {length} exceeds the rest of the archive"
            )));
        }
        Ok(length)
    }

    pub fn read_string(&mut self) -> Result<String> {
        let length = self.read_length()?;
        self.read_bytes(length).map(latin1::decode)
    }

    pub fn read_name(&mut self) -> Result<String> {
        self.expect_class(class::NAME)?;
        let id = self.read_u32()? as usize;
        if id > self.names_introduced || id >= self.names.len() {
            return Err(self.malformed(format!("name id {id} is used before it is introduced")));
        }
        if id == self.names_introduced {
            self.names_introduced += 1;
        }
        Ok(self.names[id].clone())
    }

    pub fn read_named_object_name(&mut self) -> Result<String> {
        self.expect_class(class::NAMED_OBJECT)?;
        self.expect_class(class::OBJECT)?;
        self.read_name()
    }

    pub fn read_array<T>(
        &mut self,
        mut read_item: impl FnMut(&mut Self) -> Result<T>,
    ) -> Result<Vec<T>> {
        let count = self.read_length()?;
        (0..count).map(|_| read_item(self)).collect()
    }

    pub fn expect_class(&mut self, class: Class) -> Result<()> {
        match self.class_versions.get(class.name) {
            Some(&version) => {
                expect_supported(
                    class.name,
                    format!("version {version}"),
                    format!("version {}", class.version),
                )?;
                self.classes_encountered.insert(class.name);
                Ok(())
            }
            None => Err(self.malformed(format!(
                "{} data appears without a directory entry",
                class.name
            ))),
        }
    }

    pub fn expect_absent(&mut self, what: &'static str) -> Result<()> {
        expect_supported(what, self.read_u32()?, 0)
    }

    pub fn expect_null_object(&mut self, what: &'static str) -> Result<()> {
        expect_supported(what, self.read_u32()?, NULL_OBJECT_ID)
    }

    pub fn expect_empty_tree(&mut self, what: &'static str) -> Result<()> {
        self.expect_absent(what)?;
        self.expect_null_object(what)
    }

    pub fn read_owned_object_header(&mut self, class: Class, object_size: u32) -> Result<()> {
        self.claim_next_object_id()?;
        let offset = self.offset();
        let class_name = self.read_name()?;
        if class_name != class.name {
            return Err(self.malformed_at(
                offset,
                format!("expected a {} object, found {class_name}", class.name),
            ));
        }
        expect_supported(class.name, self.read_u32()?, object_size)
    }

    pub fn read_tree<K: Ord, V>(
        &mut self,
        read_key: &mut dyn FnMut(&mut Self) -> Result<K>,
        read_value: &mut dyn FnMut(&mut Self, &K) -> Result<V>,
    ) -> Result<AvlTree<K, V>> {
        let offset = self.offset();
        let declared_count = self.read_u32()? as usize;
        let root = self.read_tree_node(None, read_key, read_value)?;
        let tree =
            AvlTree::from_serialized(root).map_err(|reason| self.malformed_at(offset, reason))?;
        if tree.len() != declared_count {
            return Err(self.malformed_at(offset, "tree node count / header mismatch"));
        }
        Ok(tree)
    }

    fn read_tree_node<K, V>(
        &mut self,
        parent_object_id: Option<u32>,
        read_key: &mut dyn FnMut(&mut Self) -> Result<K>,
        read_value: &mut dyn FnMut(&mut Self, &K) -> Result<V>,
    ) -> Result<Option<Box<SerializedNode<K, V>>>> {
        let Some(object_id) = self.claim_next_object_id_unless_null()? else {
            return Ok(None);
        };
        let key = read_key(self)?;
        let value = read_value(self, &key)?;
        let height = self.read_u32()?;
        if self.read_optional_u32()? != parent_object_id {
            return Err(self.malformed("tree node does not point back at its parent"));
        }
        let left = self.read_tree_node(Some(object_id), read_key, read_value)?;
        let right = self.read_tree_node(Some(object_id), read_key, read_value)?;
        let balance = self.bytes.i16()?;
        Ok(Some(Box::new(SerializedNode {
            key,
            value,
            height,
            balance,
            left,
            right,
        })))
    }

    fn claim_next_object_id(&mut self) -> Result<u32> {
        match self.claim_next_object_id_unless_null()? {
            Some(object_id) => Ok(object_id),
            None => Err(self.malformed("an object is missing where one is required")),
        }
    }

    fn claim_next_object_id_unless_null(&mut self) -> Result<Option<u32>> {
        let Some(object_id) = self.read_optional_u32()? else {
            return Ok(None);
        };
        if object_id != self.next_object_id {
            let expected = self.next_object_id;
            return Err(self.malformed(format!(
                "object id {object_id} is out of sequence (expected {expected})"
            )));
        }
        self.next_object_id += 1;
        Ok(Some(object_id))
    }

    pub fn read_hash_table<V>(
        &mut self,
        bin_count: u32,
        read_value: &mut dyn FnMut(&mut Self) -> Result<V>,
    ) -> Result<HashTable<V>> {
        let offset = self.offset();
        let declared_entry_count = self.read_u32()? as usize;
        let occupied_bin_count = self.read_u32()?;
        let mut table = HashTable::new(bin_count);

        for _ in 0..occupied_bin_count {
            let bin = self.read_u32()?;
            if table
                .bins
                .last_key_value()
                .is_some_and(|(&previous, _)| bin <= previous)
            {
                return Err(self.malformed("hash table bins are not in ascending order"));
            }
            let entries_in_bin = self
                .read_tree(&mut |reader| reader.read_string(), &mut |reader, _| {
                    read_value(reader)
                })?;
            if let Some((misfiled, _)) = entries_in_bin
                .iter()
                .find(|(key, _)| table.bin_of(key) != bin)
            {
                return Err(self.malformed(format!(
                    "{misfiled} is filed under the wrong hash table bin"
                )));
            }
            table.bins.insert(bin, entries_in_bin);
        }

        if table.len() != declared_entry_count {
            return Err(self.malformed_at(
                offset,
                "a hash table's entry count disagrees with its contents",
            ));
        }
        Ok(table)
    }

    fn read_class_table(&mut self) -> Result<BTreeMap<String, u16>> {
        let classes =
            self.read_hash_table(CLASS_TABLE_BIN_COUNT, &mut |reader| reader.read_u16())?;
        let most_classes_sharing_a_bin = classes.bins.values().map(AvlTree::len).max().unwrap_or(0);
        if most_classes_sharing_a_bin > 1 {
            expect_supported(
                "classes sharing a class table bin",
                most_classes_sharing_a_bin,
                1,
            )?;
        }
        Ok(classes
            .entries()
            .map(|(name, &version)| (name.clone(), version))
            .collect())
    }

    fn read_name_table(&mut self) -> Result<Vec<String>> {
        let offset = self.offset();
        let stored_names_by_id = self
            .read_tree(&mut |reader| reader.read_u32(), &mut |reader, _| {
                reader.read_string()
            })?;
        let stored_ids_by_name = self
            .read_tree(&mut |reader| reader.read_string(), &mut |reader, _| {
                reader.read_u32()
            })?;

        let names: Vec<String> = stored_names_by_id
            .iter()
            .map(|(_, name)| name.clone())
            .collect();
        if stored_names_by_id != names_by_id(&names) || stored_ids_by_name != ids_by_name(&names) {
            return Err(self.malformed_at(
                offset,
                "the name table was not built by inserting names in id order",
            ));
        }
        Ok(names)
    }
}

fn read_header(bytes: &mut Reader) -> Result<Licensee> {
    let magic: [u8; 4] = bytes.array()?;
    if magic != LITTLE_ENDIAN_MAGIC {
        return Err(Error::NotAnArchive(magic));
    }
    expect_supported("SDK version", bytes.u32()?, SDK_VERSION)?;
    expect_supported("file format version", bytes.u32()?, FILE_FORMAT_VERSION)?;
    let licensee = Licensee {
        name: read_nul_terminated_string(bytes)?,
        project: read_nul_terminated_string(bytes)?,
        version: bytes.u32()?,
    };
    expect_supported("directory version", bytes.u16()?, DIRECTORY_VERSION)?;
    Ok(licensee)
}

fn read_nul_terminated_string(bytes: &mut Reader) -> Result<String> {
    let offset = bytes.offset();
    let length = bytes.u32()? as usize;
    match bytes.take(length)?.split_last() {
        Some((0, text)) => Ok(latin1::decode(text)),
        _ => Err(Error::Malformed {
            offset,
            reason: "a header string is not NUL-terminated".to_owned(),
        }),
    }
}

#[derive(Default)]
pub(crate) struct ArchiveWriter {
    bytes: Writer,
    next_object_id: u32,
    names: Vec<String>,
    name_ids: HashMap<String, u32>,
    declared_classes: Vec<Class>,
}

impl ArchiveWriter {
    pub fn write_bytes(&mut self, bytes: &[u8]) {
        self.bytes.put(bytes);
    }

    pub fn write_u16(&mut self, value: u16) {
        self.bytes.u16(value);
    }

    pub fn write_u32(&mut self, value: u32) {
        self.bytes.u32(value);
    }

    pub fn write_i32(&mut self, value: i32) {
        self.bytes.i32(value);
    }

    pub fn write_f32(&mut self, value: f32) {
        self.bytes.f32(value);
    }

    pub fn write_bool(&mut self, value: bool) {
        self.write_u32(u32::from(value));
    }

    pub fn write_optional_u32(&mut self, value: Option<u32>) {
        self.write_u32(value.unwrap_or(NULL_OBJECT_ID));
    }

    pub fn write_length(&mut self, length: usize) {
        self.write_u32(count_as_u32(length));
    }

    pub fn write_string(&mut self, text: &str) -> Result<()> {
        let encoded = latin1::encode(text)?;
        self.write_length(encoded.len());
        self.write_bytes(&encoded);
        Ok(())
    }

    pub fn write_name(&mut self, name: &str) {
        self.declare_class(class::NAME);
        let id = match self.name_ids.get(name) {
            Some(&id) => id,
            None => {
                let id = count_as_u32(self.names.len());
                self.names.push(name.to_owned());
                self.name_ids.insert(name.to_owned(), id);
                id
            }
        };
        self.write_u32(id);
    }

    pub fn write_named_object_name(&mut self, name: &str) {
        self.declare_class(class::NAMED_OBJECT);
        self.declare_class(class::OBJECT);
        self.write_name(name);
    }

    pub fn write_array<T>(
        &mut self,
        items: &[T],
        mut write_item: impl FnMut(&mut Self, &T) -> Result<()>,
    ) -> Result<()> {
        self.write_length(items.len());
        items.iter().try_for_each(|item| write_item(self, item))
    }

    pub fn declare_class(&mut self, class: Class) {
        if !self.declared_classes.contains(&class) {
            self.declared_classes.push(class);
        }
    }

    pub fn write_absent(&mut self) {
        self.write_u32(0);
    }

    pub fn write_null_object(&mut self) {
        self.write_u32(NULL_OBJECT_ID);
    }

    pub fn write_empty_tree(&mut self) {
        self.write_absent();
        self.write_null_object();
    }

    pub fn write_owned_object_header(&mut self, class: Class, object_size: u32) {
        self.write_next_object_id();
        self.write_name(class.name);
        self.write_u32(object_size);
    }

    pub fn write_tree<K, V>(
        &mut self,
        tree: &AvlTree<K, V>,
        write_key: &mut dyn FnMut(&mut Self, &K) -> Result<()>,
        write_value: &mut dyn FnMut(&mut Self, &K, &V) -> Result<()>,
    ) -> Result<()> {
        self.write_length(tree.len());
        self.write_tree_node(tree, tree.root(), None, write_key, write_value)
    }

    fn write_tree_node<K, V>(
        &mut self,
        tree: &AvlTree<K, V>,
        node: Option<NodeId>,
        parent_object_id: Option<u32>,
        write_key: &mut dyn FnMut(&mut Self, &K) -> Result<()>,
        write_value: &mut dyn FnMut(&mut Self, &K, &V) -> Result<()>,
    ) -> Result<()> {
        let Some(node) = node else {
            self.write_null_object();
            return Ok(());
        };
        let node = tree.node(node);
        let object_id = self.write_next_object_id();
        write_key(self, node.key)?;
        write_value(self, node.key, node.value)?;
        self.write_u32(node.height);
        self.write_optional_u32(parent_object_id);
        self.write_tree_node(tree, node.left, Some(object_id), write_key, write_value)?;
        self.write_tree_node(tree, node.right, Some(object_id), write_key, write_value)?;
        self.bytes.i16(node.balance);
        Ok(())
    }

    fn write_next_object_id(&mut self) -> u32 {
        let object_id = self.next_object_id;
        self.next_object_id += 1;
        self.write_u32(object_id);
        object_id
    }

    fn write_header(&mut self, licensee: &Licensee) -> Result<()> {
        self.write_bytes(&LITTLE_ENDIAN_MAGIC);
        self.write_u32(SDK_VERSION);
        self.write_u32(FILE_FORMAT_VERSION);
        self.write_string(&format!("{}\0", licensee.name))?;
        self.write_string(&format!("{}\0", licensee.project))?;
        self.write_u32(licensee.version);
        self.write_u16(DIRECTORY_VERSION);
        Ok(())
    }

    pub fn write_hash_table<V>(
        &mut self,
        table: &HashTable<V>,
        write_value: &mut dyn FnMut(&mut Self, &V),
    ) -> Result<()> {
        self.write_length(table.len());
        self.write_length(table.bins.len());
        for (&bin, entries_in_bin) in &table.bins {
            self.write_u32(bin);
            self.write_tree(
                entries_in_bin,
                &mut |writer, key| writer.write_string(key),
                &mut |writer, _, value| {
                    write_value(writer, value);
                    Ok(())
                },
            )?;
        }
        Ok(())
    }

    fn write_class_table(&mut self, classes: &[Class]) -> Result<()> {
        let mut class_versions = HashTable::new(CLASS_TABLE_BIN_COUNT);
        for class in classes {
            class_versions.insert(class.name, class.version);
        }
        self.write_hash_table(&class_versions, &mut |writer, &version| {
            writer.write_u16(version)
        })
    }

    fn write_name_table(&mut self, names: &[String]) -> Result<()> {
        self.write_tree(
            &names_by_id(names),
            &mut |writer, &id| {
                writer.write_u32(id);
                Ok(())
            },
            &mut |writer, _, name| writer.write_string(name),
        )?;
        self.write_tree(
            &ids_by_name(names),
            &mut |writer, name| writer.write_string(name),
            &mut |writer, _, &id| {
                writer.write_u32(id);
                Ok(())
            },
        )
    }
}

pub(crate) fn read_archive<T>(
    archive: &[u8],
    read_body: impl FnOnce(&mut ArchiveReader) -> Result<T>,
) -> Result<T> {
    let mut reader = ArchiveReader::open(archive)?;
    let body = read_body(&mut reader)?;
    reader.finish()?;
    Ok(body)
}

/// The directory precedes the body but lists the names and classes the body uses, so the body is
/// written once to discover them and once more after the directory.
pub(crate) fn write_archive(
    licensee: &Licensee,
    write_body: &dyn Fn(&mut ArchiveWriter) -> Result<()>,
) -> Result<Vec<u8>> {
    let mut survey = ArchiveWriter::default();
    write_body(&mut survey)?;

    let mut archive = ArchiveWriter::default();
    archive.write_header(licensee)?;
    archive.write_class_table(&survey.declared_classes)?;
    archive.write_name_table(&survey.names)?;
    write_body(&mut archive)?;
    Ok(archive.bytes.into_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn class_names_hash_to_the_bins_found_in_game_archives() {
        let observed_bins = [
            ("FxObject", 26),
            ("FxEventList", 33),
            ("FxAnim", 72),
            ("FxNamedObject", 95),
            ("FxCompressedAnimCurve", 98),
            ("FxName", 100),
            ("FxAnimGroup", 117),
            ("FxBone", 7),
            ("FxActor", 28),
            ("FxMasterBoneList", 79),
        ];
        let class_table = HashTable::<u16>::new(CLASS_TABLE_BIN_COUNT);
        for (class_name, bin) in observed_bins {
            assert_eq!(class_table.bin_of(class_name), bin, "{class_name}");
        }
    }
}
