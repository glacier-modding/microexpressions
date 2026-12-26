use serde::Serialize;

use crate::archive::{ArchiveReader, ArchiveWriter, HashTable, class};
use crate::error::{Error, Result};

const NODE_INDEX_BIN_COUNT: u32 = 1 << 11;
const BITS_PER_WORD: usize = u32::BITS as usize;

macro_rules! define_archive_i32_enum {
    ($name:ident, $described_as:literal, { $($variant:ident = $stored_as:literal),+ $(,)? }) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
        pub enum $name {
            $($variant),+
        }

        impl $name {
            fn read(reader: &mut ArchiveReader) -> Result<Self> {
                let offset = reader.offset();
                match reader.read_i32()? {
                    $($stored_as => Ok(Self::$variant),)+
                    unknown => Err(reader.malformed_at(offset, format!("{unknown} is not a {}", $described_as))),
                }
            }

            fn write(self, writer: &mut ArchiveWriter) {
                writer.write_i32(match self {
                    $(Self::$variant => $stored_as),+
                });
            }
        }
    };
}

define_archive_i32_enum!(NodeKind, "face graph node type", {
    Combiner = 0,
    Delta = 1,
    CurrentTime = 2,
    GenericTarget = 3,
    BonePose = 4,
    MorphTarget = 5,
    MaterialParameter = 6,
    MaterialParameterUe3 = 7,
    MorphTargetUe3 = 8,
    BoneWeight = 9,
});

define_archive_i32_enum!(InputOperation, "node input operation", {
    Sum = 0,
    Multiply = 1,
    Max = 2,
    Min = 3,
});

define_archive_i32_enum!(LinkFunction, "link function", {
    Null = 0,
    Linear = 1,
    Quadratic = 2,
    Cubic = 3,
    SquareRoot = 4,
    Negate = 5,
    Inverse = 6,
    OneClamp = 7,
    Constant = 8,
    Corrective = 9,
    ClampedLinear = 10,
    TrueQuadratic = 11,
});

define_archive_i32_enum!(UserPropertyKind, "user property type", {
    Integer = 0,
    Bool = 1,
    Real = 2,
    String = 3,
    Choice = 4,
});

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct FaceGraph {
    pub nodes: Vec<FaceGraphNode>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct FaceGraphNode {
    pub name: String,
    pub kind: NodeKind,
    pub min: f32,
    pub max: f32,
    pub input_operation: InputOperation,
    pub inputs: Vec<FaceGraphLink>,
    pub user_properties: Vec<UserProperty>,
    pub default_value: f32,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct FaceGraphLink {
    pub source_node: u32,
    pub default_value: f32,
    pub function: LinkFunction,
    pub parameters: Vec<f32>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct UserProperty {
    pub name: String,
    pub kind: UserPropertyKind,
    pub integer: i32,
    pub real: f32,
    pub choices: Vec<String>,
}

struct NodeEvaluation {
    kind: NodeKind,
    min: f32,
    max: f32,
    input_operation: InputOperation,
    inputs: Vec<FaceGraphLink>,
}

/// Stored alongside the nodes to speed up the runtime, but fully determined by them.
#[derive(PartialEq)]
struct LookupTables {
    active_nodes: Bitset,
    nodes_affected_by_each_node: Vec<Bitset>,
    node_indices_by_name: HashTable<u32>,
    has_current_time_nodes: bool,
}

#[derive(Clone, PartialEq)]
struct Bitset {
    length: usize,
    words: Vec<u32>,
}

impl FaceGraph {
    pub fn index_of(&self, node_name: &str) -> Option<usize> {
        self.nodes.iter().position(|node| node.name == node_name)
    }

    pub(crate) fn read(reader: &mut ArchiveReader) -> Result<Self> {
        reader.expect_class(class::COMPILED_FACE_GRAPH)?;
        let offset = reader.offset();
        let evaluations = reader.read_array(NodeEvaluation::read)?;
        let names = reader.read_array(|reader| reader.read_name())?;
        let user_properties = reader.read_array(|reader| reader.read_array(UserProperty::read))?;
        let stored_tables = LookupTables {
            active_nodes: Bitset::read(reader)?,
            nodes_affected_by_each_node: reader.read_array(Bitset::read)?,
            node_indices_by_name: HashTable::new(NODE_INDEX_BIN_COUNT),
            has_current_time_nodes: false,
        };
        let default_values = reader.read_array(|reader| reader.read_f32())?;
        let stored_tables = LookupTables {
            node_indices_by_name: reader
                .read_hash_table(NODE_INDEX_BIN_COUNT, &mut |reader| reader.read_u32())?,
            has_current_time_nodes: reader.read_bool()?,
            ..stored_tables
        };

        let node_count = evaluations.len();
        if [names.len(), user_properties.len(), default_values.len()] != [node_count; 3] {
            return Err(
                reader.malformed_at(offset, "the face graph's per-node lists differ in length")
            );
        }
        let nodes = evaluations
            .into_iter()
            .zip(names)
            .zip(user_properties)
            .zip(default_values)
            .map(
                |(((evaluation, name), user_properties), default_value)| FaceGraphNode {
                    name,
                    kind: evaluation.kind,
                    min: evaluation.min,
                    max: evaluation.max,
                    input_operation: evaluation.input_operation,
                    inputs: evaluation.inputs,
                    user_properties,
                    default_value,
                },
            )
            .collect();

        let face_graph = Self { nodes };
        match face_graph.lookup_tables() {
            Ok(derived_tables) if derived_tables == stored_tables => Ok(face_graph),
            Ok(_) => Err(reader.malformed_at(
                offset,
                "the face graph's lookup tables disagree with its nodes",
            )),
            Err(reason) => Err(reader.malformed_at(offset, reason)),
        }
    }

    pub(crate) fn write(&self, writer: &mut ArchiveWriter) -> Result<()> {
        let tables = self.lookup_tables().map_err(Error::Unwritable)?;
        writer.declare_class(class::COMPILED_FACE_GRAPH);
        writer.write_array(&self.nodes, |writer, node| node.write_evaluation(writer))?;
        writer.write_array(&self.nodes, |writer, node| {
            writer.write_name(&node.name);
            Ok(())
        })?;
        writer.write_array(&self.nodes, |writer, node| {
            writer.write_array(&node.user_properties, |writer, property| {
                property.write(writer)
            })
        })?;
        tables.active_nodes.write(writer);
        writer.write_array(
            &tables.nodes_affected_by_each_node,
            |writer, affected_nodes| {
                affected_nodes.write(writer);
                Ok(())
            },
        )?;
        writer.write_array(&self.nodes, |writer, node| {
            writer.write_f32(node.default_value);
            Ok(())
        })?;
        writer.write_hash_table(&tables.node_indices_by_name, &mut |writer, &index| {
            writer.write_u32(index)
        })?;
        writer.write_bool(tables.has_current_time_nodes);
        Ok(())
    }

    fn lookup_tables(&self) -> std::result::Result<LookupTables, String> {
        let node_count = self.nodes.len();
        let mut consumers_of_each_node = vec![Vec::new(); node_count];
        for (consumer, node) in self.nodes.iter().enumerate() {
            for link in &node.inputs {
                consumers_of_each_node
                    .get_mut(link.source_node as usize)
                    .ok_or_else(|| {
                        format!(
                            "{} takes input from node {}, which does not exist",
                            node.name, link.source_node
                        )
                    })?
                    .push(consumer);
            }
        }

        let mut node_indices_by_name = HashTable::new(NODE_INDEX_BIN_COUNT);
        for (index, node) in (0u32..).zip(&self.nodes) {
            node_indices_by_name.insert(&node.name, index);
        }

        Ok(LookupTables {
            active_nodes: Bitset::cleared(node_count),
            nodes_affected_by_each_node: (0..node_count)
                .map(|changed_node| nodes_affected_by(changed_node, &consumers_of_each_node))
                .collect(),
            node_indices_by_name,
            has_current_time_nodes: self
                .nodes
                .iter()
                .any(|node| node.kind == NodeKind::CurrentTime),
        })
    }
}

fn nodes_affected_by(changed_node: usize, consumers_of_each_node: &[Vec<usize>]) -> Bitset {
    let mut affected = Bitset::cleared(consumers_of_each_node.len());
    let mut unvisited = vec![changed_node];
    while let Some(node) = unvisited.pop() {
        if !affected.contains(node) {
            affected.insert(node);
            unvisited.extend(&consumers_of_each_node[node]);
        }
    }
    affected
}

pub(crate) fn reciprocal_or_one(value: f32) -> f32 {
    if value == 0.0 { 1.0 } else { 1.0 / value }
}

impl NodeEvaluation {
    fn read(reader: &mut ArchiveReader) -> Result<Self> {
        let kind = NodeKind::read(reader)?;
        let min = read_with_reciprocal(reader)?;
        let max = read_with_reciprocal(reader)?;
        Ok(Self {
            kind,
            min,
            max,
            input_operation: InputOperation::read(reader)?,
            inputs: reader.read_array(FaceGraphLink::read)?,
        })
    }
}

fn read_with_reciprocal(reader: &mut ArchiveReader) -> Result<f32> {
    let offset = reader.offset();
    let value = reader.read_f32()?;
    let stored_reciprocal = reader.read_f32()?;
    if stored_reciprocal.to_bits() != reciprocal_or_one(value).to_bits() {
        return Err(reader.malformed_at(
            offset,
            format!("{stored_reciprocal} is stored as the reciprocal of {value}"),
        ));
    }
    Ok(value)
}

impl FaceGraphNode {
    fn write_evaluation(&self, writer: &mut ArchiveWriter) -> Result<()> {
        self.kind.write(writer);
        for limit in [self.min, self.max] {
            writer.write_f32(limit);
            writer.write_f32(reciprocal_or_one(limit));
        }
        self.input_operation.write(writer);
        writer.write_array(&self.inputs, |writer, link| link.write(writer))
    }
}

impl FaceGraphLink {
    fn read(reader: &mut ArchiveReader) -> Result<Self> {
        Ok(Self {
            source_node: reader.read_u32()?,
            default_value: reader.read_f32()?,
            function: LinkFunction::read(reader)?,
            parameters: reader.read_array(|reader| reader.read_f32())?,
        })
    }

    fn write(&self, writer: &mut ArchiveWriter) -> Result<()> {
        writer.write_u32(self.source_node);
        writer.write_f32(self.default_value);
        self.function.write(writer);
        writer.write_array(&self.parameters, |writer, &parameter| {
            writer.write_f32(parameter);
            Ok(())
        })
    }
}

impl UserProperty {
    fn read(reader: &mut ArchiveReader) -> Result<Self> {
        reader.expect_class(class::USER_PROPERTY)?;
        Ok(Self {
            name: reader.read_named_object_name()?,
            kind: UserPropertyKind::read(reader)?,
            integer: reader.read_i32()?,
            real: reader.read_f32()?,
            choices: reader.read_array(|reader| reader.read_string())?,
        })
    }

    fn write(&self, writer: &mut ArchiveWriter) -> Result<()> {
        writer.declare_class(class::USER_PROPERTY);
        writer.write_named_object_name(&self.name);
        self.kind.write(writer);
        writer.write_i32(self.integer);
        writer.write_f32(self.real);
        writer.write_array(&self.choices, |writer, choice| writer.write_string(choice))
    }
}

impl Bitset {
    fn cleared(length: usize) -> Self {
        Self {
            length,
            words: vec![0; length.div_ceil(BITS_PER_WORD)],
        }
    }

    fn insert(&mut self, index: usize) {
        self.words[index / BITS_PER_WORD] |= 1 << (index % BITS_PER_WORD);
    }

    fn contains(&self, index: usize) -> bool {
        self.words[index / BITS_PER_WORD] & (1 << (index % BITS_PER_WORD)) != 0
    }

    fn read(reader: &mut ArchiveReader) -> Result<Self> {
        let length = reader.read_u32()? as usize;
        let words = (0..length.div_ceil(BITS_PER_WORD))
            .map(|_| reader.read_u32())
            .collect::<Result<_>>()?;
        Ok(Self { length, words })
    }

    fn write(&self, writer: &mut ArchiveWriter) {
        writer.write_length(self.length);
        self.words.iter().for_each(|&word| writer.write_u32(word));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn node(name: &str, source_nodes: &[u32]) -> FaceGraphNode {
        FaceGraphNode {
            name: name.to_owned(),
            kind: NodeKind::Combiner,
            min: 0.0,
            max: 1.0,
            input_operation: InputOperation::Sum,
            inputs: source_nodes
                .iter()
                .map(|&source_node| FaceGraphLink {
                    source_node,
                    default_value: 0.0,
                    function: LinkFunction::Linear,
                    parameters: vec![1.0, 0.0, 0.0, 0.0],
                })
                .collect(),
            user_properties: Vec::new(),
            default_value: 0.0,
        }
    }

    fn affected_by(face_graph: &FaceGraph, changed_node: usize) -> Vec<usize> {
        let affected = &face_graph
            .lookup_tables()
            .unwrap()
            .nodes_affected_by_each_node[changed_node];
        (0..face_graph.nodes.len())
            .filter(|&index| affected.contains(index))
            .collect()
    }

    #[test]
    fn a_node_affects_itself_and_everything_downstream() {
        let face_graph = FaceGraph {
            nodes: vec![
                node("Happy", &[]),
                node("Dialogue", &[]),
                node("Happy_Dialogue", &[0, 1]),
                node("Corner_L_Up", &[2]),
            ],
        };

        assert_eq!(affected_by(&face_graph, 0), [0, 2, 3]);
        assert_eq!(affected_by(&face_graph, 2), [2, 3]);
        assert_eq!(affected_by(&face_graph, 3), [3]);
    }

    #[test]
    fn links_to_missing_nodes_are_reported() {
        let face_graph = FaceGraph {
            nodes: vec![node("open", &[7])],
        };
        assert!(face_graph.lookup_tables().is_err());
    }

    #[test]
    fn nodes_are_found_by_name() {
        let face_graph = FaceGraph {
            nodes: vec![node("open", &[]), node("W", &[])],
        };
        assert_eq!(face_graph.index_of("W"), Some(1));
        assert_eq!(face_graph.index_of("w"), None);
    }
}
