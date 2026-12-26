use std::borrow::Borrow;
use std::cmp::Ordering;

use serde::{Serialize, Serializer};

#[derive(Clone, Debug)]
pub struct AvlTree<K, V> {
    nodes: Vec<Node<K, V>>,
    root: Option<usize>,
}

#[derive(Clone, Debug)]
struct Node<K, V> {
    key: K,
    value: V,
    height: u32,
    left: Option<usize>,
    right: Option<usize>,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct NodeId(usize);

pub(crate) struct NodeView<'a, K, V> {
    pub key: &'a K,
    pub value: &'a V,
    pub height: u32,
    pub balance: i16,
    pub left: Option<NodeId>,
    pub right: Option<NodeId>,
}

pub(crate) struct SerializedNode<K, V> {
    pub key: K,
    pub value: V,
    pub height: u32,
    pub balance: i16,
    pub left: Option<Box<SerializedNode<K, V>>>,
    pub right: Option<Box<SerializedNode<K, V>>>,
}

impl<K, V> Default for AvlTree<K, V> {
    fn default() -> Self {
        Self {
            nodes: Vec::new(),
            root: None,
        }
    }
}

impl<K, V> AvlTree<K, V> {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn len(&self) -> usize {
        self.nodes.len()
    }

    pub fn is_empty(&self) -> bool {
        self.nodes.is_empty()
    }

    pub fn iter(&self) -> InOrder<'_, K, V> {
        let mut in_order = InOrder {
            tree: self,
            pending: Vec::new(),
        };
        in_order.descend_left(self.root);
        in_order
    }

    pub fn values_mut(&mut self) -> impl Iterator<Item = &mut V> {
        self.nodes.iter_mut().map(|node| &mut node.value)
    }

    pub(crate) fn root(&self) -> Option<NodeId> {
        self.root.map(NodeId)
    }

    pub(crate) fn node(&self, id: NodeId) -> NodeView<'_, K, V> {
        let node = &self.nodes[id.0];
        NodeView {
            key: &node.key,
            value: &node.value,
            height: node.height,
            balance: i16::try_from(self.balance_of(id.0)).expect("balance factors stay within one"),
            left: node.left.map(NodeId),
            right: node.right.map(NodeId),
        }
    }

    fn height_of(&self, subtree: Option<usize>) -> u32 {
        subtree.map_or(0, |index| self.nodes[index].height)
    }

    fn balance_of(&self, index: usize) -> i64 {
        let node = &self.nodes[index];
        i64::from(self.height_of(node.right)) - i64::from(self.height_of(node.left))
    }

    fn refresh_height(&mut self, index: usize) {
        let node = &self.nodes[index];
        let tallest_child = self.height_of(node.left).max(self.height_of(node.right));
        self.nodes[index].height = tallest_child + 1;
    }

    fn rotated_left(&mut self, index: usize) -> usize {
        let pivot = self.nodes[index]
            .right
            .expect("a left rotation needs a right child");
        self.nodes[index].right = self.nodes[pivot].left;
        self.nodes[pivot].left = Some(index);
        self.refresh_height(index);
        self.refresh_height(pivot);
        pivot
    }

    fn rotated_right(&mut self, index: usize) -> usize {
        let pivot = self.nodes[index]
            .left
            .expect("a right rotation needs a left child");
        self.nodes[index].left = self.nodes[pivot].right;
        self.nodes[pivot].right = Some(index);
        self.refresh_height(index);
        self.refresh_height(pivot);
        pivot
    }

    fn rebalanced(&mut self, index: usize) -> usize {
        self.refresh_height(index);
        match self.balance_of(index) {
            2 => {
                let right = self.nodes[index]
                    .right
                    .expect("a right-heavy node has a right child");
                if self.balance_of(right) < 0 {
                    self.nodes[index].right = Some(self.rotated_right(right));
                }
                self.rotated_left(index)
            }
            -2 => {
                let left = self.nodes[index]
                    .left
                    .expect("a left-heavy node has a left child");
                if self.balance_of(left) > 0 {
                    self.nodes[index].left = Some(self.rotated_left(left));
                }
                self.rotated_right(index)
            }
            _ => index,
        }
    }
}

impl<K: Ord, V> AvlTree<K, V> {
    pub fn insert(&mut self, key: K, value: V) -> Option<V> {
        let mut displaced = None;
        self.root = Some(self.insert_below(self.root, key, value, &mut displaced));
        displaced
    }

    pub fn get<Q>(&self, key: &Q) -> Option<&V>
    where
        K: Borrow<Q>,
        Q: Ord + ?Sized,
    {
        let mut cursor = self.root;
        while let Some(index) = cursor {
            let node = &self.nodes[index];
            cursor = match key.cmp(node.key.borrow()) {
                Ordering::Less => node.left,
                Ordering::Greater => node.right,
                Ordering::Equal => return Some(&node.value),
            };
        }
        None
    }

    fn insert_below(
        &mut self,
        subtree: Option<usize>,
        key: K,
        value: V,
        displaced: &mut Option<V>,
    ) -> usize {
        let Some(index) = subtree else {
            self.nodes.push(Node {
                key,
                value,
                height: 1,
                left: None,
                right: None,
            });
            return self.nodes.len() - 1;
        };
        match key.cmp(&self.nodes[index].key) {
            Ordering::Less => {
                let left = self.insert_below(self.nodes[index].left, key, value, displaced);
                self.nodes[index].left = Some(left);
            }
            Ordering::Greater => {
                let right = self.insert_below(self.nodes[index].right, key, value, displaced);
                self.nodes[index].right = Some(right);
            }
            Ordering::Equal => {
                *displaced = Some(std::mem::replace(&mut self.nodes[index].value, value));
                return index;
            }
        }
        self.rebalanced(index)
    }

    pub(crate) fn from_serialized(
        root: Option<Box<SerializedNode<K, V>>>,
    ) -> Result<Self, &'static str> {
        let mut tree = Self::new();
        tree.root = tree.adopt(root)?;
        let keys_ascend = tree
            .iter()
            .map(|(key, _)| key)
            .is_sorted_by(|earlier, later| earlier < later);
        if !keys_ascend {
            return Err("tree keys are not in search order");
        }
        Ok(tree)
    }

    fn adopt(
        &mut self,
        node: Option<Box<SerializedNode<K, V>>>,
    ) -> Result<Option<usize>, &'static str> {
        let Some(node) = node else { return Ok(None) };
        let SerializedNode {
            key,
            value,
            height,
            balance,
            left,
            right,
        } = *node;
        let left = self.adopt(left)?;
        let right = self.adopt(right)?;
        let index = self.nodes.len();
        self.nodes.push(Node {
            key,
            value,
            height: 1,
            left,
            right,
        });
        self.refresh_height(index);

        let shape_balance = self.balance_of(index);
        if self.nodes[index].height != height {
            return Err("stored node height disagrees with the tree shape");
        }
        if shape_balance != i64::from(balance) {
            return Err("stored balance factor disagrees with the tree shape");
        }
        if shape_balance.abs() > 1 {
            return Err("tree is not height-balanced");
        }
        Ok(Some(index))
    }
}

impl<K: Ord, V> FromIterator<(K, V)> for AvlTree<K, V> {
    fn from_iter<I: IntoIterator<Item = (K, V)>>(entries: I) -> Self {
        let mut tree = Self::new();
        for (key, value) in entries {
            tree.insert(key, value);
        }
        tree
    }
}

impl<K: PartialEq, V: PartialEq> PartialEq for AvlTree<K, V> {
    fn eq(&self, other: &Self) -> bool {
        subtrees_match(self, self.root, other, other.root)
    }
}

fn subtrees_match<K: PartialEq, V: PartialEq>(
    ours: &AvlTree<K, V>,
    our_subtree: Option<usize>,
    theirs: &AvlTree<K, V>,
    their_subtree: Option<usize>,
) -> bool {
    match (our_subtree, their_subtree) {
        (None, None) => true,
        (Some(our_index), Some(their_index)) => {
            let (our_node, their_node) = (&ours.nodes[our_index], &theirs.nodes[their_index]);
            our_node.key == their_node.key
                && our_node.value == their_node.value
                && subtrees_match(ours, our_node.left, theirs, their_node.left)
                && subtrees_match(ours, our_node.right, theirs, their_node.right)
        }
        _ => false,
    }
}

pub struct InOrder<'a, K, V> {
    tree: &'a AvlTree<K, V>,
    pending: Vec<usize>,
}

impl<K, V> InOrder<'_, K, V> {
    fn descend_left(&mut self, mut subtree: Option<usize>) {
        while let Some(index) = subtree {
            self.pending.push(index);
            subtree = self.tree.nodes[index].left;
        }
    }
}

impl<'a, K, V> Iterator for InOrder<'a, K, V> {
    type Item = (&'a K, &'a V);

    fn next(&mut self) -> Option<Self::Item> {
        let index = self.pending.pop()?;
        let node = &self.tree.nodes[index];
        self.descend_left(node.right);
        Some((&node.key, &node.value))
    }
}

impl<'a, K, V> IntoIterator for &'a AvlTree<K, V> {
    type Item = (&'a K, &'a V);
    type IntoIter = InOrder<'a, K, V>;

    fn into_iter(self) -> Self::IntoIter {
        self.iter()
    }
}

impl<K: Serialize, V: Serialize> Serialize for AvlTree<K, V> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_map(self.iter())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key_at(tree: &AvlTree<u32, ()>, id: Option<NodeId>) -> Option<u32> {
        id.map(|id| *tree.node(id).key)
    }

    #[test]
    fn ascending_insertions_match_the_shape_found_in_game_archives() {
        let tree: AvlTree<u32, ()> = (0..13).map(|id| (id, ())).collect();
        let root = tree.node(tree.root().unwrap());
        let right = tree.node(root.right.unwrap());

        assert_eq!((*root.key, root.height, root.balance), (7, 4, 0));
        assert_eq!(key_at(&tree, root.left), Some(3));
        assert_eq!((*right.key, right.balance), (9, 1));
        assert_eq!(key_at(&tree, right.left), Some(8));
        assert_eq!(key_at(&tree, right.right), Some(11));
    }

    #[test]
    fn scattered_insertions_stay_ordered_and_balanced() {
        let mut tree = AvlTree::new();
        for step in 0..1000u32 {
            tree.insert(step.wrapping_mul(2_654_435_761) % 4096, step);
        }
        let keys: Vec<u32> = tree.iter().map(|(key, _)| *key).collect();

        assert!(keys.is_sorted_by(|earlier, later| earlier < later));
        assert!((0..tree.len()).all(|index| tree.balance_of(index).abs() <= 1));
    }

    #[test]
    fn inserting_an_existing_key_replaces_its_value() {
        let mut tree = AvlTree::new();
        assert_eq!(tree.insert("open", 1), None);
        assert_eq!(tree.insert("open", 2), Some(1));
        assert_eq!(tree.get("open"), Some(&2));
        assert_eq!(tree.len(), 1);
    }

    #[test]
    fn serialized_nodes_with_a_wrong_height_are_rejected() {
        let leaf = SerializedNode {
            key: 1,
            value: (),
            height: 3,
            balance: 0,
            left: None,
            right: None,
        };
        assert!(AvlTree::from_serialized(Some(Box::new(leaf))).is_err());
    }
}
