//! Owned Rust values for libmpv's `mpv_node` trees.
//!
//! [`Node`] is what the rest of Irys works with. [`RawNode`] is a temporary
//! C-compatible copy of a `Node` that stays valid while libmpv reads it (for
//! example the named arguments of an asynchronous command; mpv copies them
//! before the call returns).

use std::ffi::{CStr, CString, NulError, c_char, c_int, c_void};
use std::ptr;

use super::ffi::{
    MPV_FORMAT_BYTE_ARRAY, MPV_FORMAT_DOUBLE, MPV_FORMAT_FLAG, MPV_FORMAT_INT64, MPV_FORMAT_NODE_ARRAY,
    MPV_FORMAT_NODE_MAP, MPV_FORMAT_NONE, MPV_FORMAT_STRING, mpv_byte_array, mpv_node, mpv_node_list, mpv_node_u,
};

/// A value of libmpv's dynamic `mpv_node` type.
#[derive(Debug, Clone, PartialEq, Default)]
pub enum Node {
    #[default]
    None,
    String(String),
    Flag(bool),
    Int64(i64),
    Double(f64),
    Array(Vec<Node>),
    Map(Vec<(String, Node)>),
    ByteArray(Vec<u8>),
}

impl Node {
    /// Build a map node from key/value pairs.
    pub fn map<K: Into<String>>(entries: impl IntoIterator<Item = (K, Node)>) -> Node {
        Node::Map(entries.into_iter().map(|(key, value)| (key.into(), value)).collect())
    }

    /// Look up a key of a map node.
    pub fn get(&self, key: &str) -> Option<&Node> {
        match self {
            Node::Map(entries) => entries.iter().find(|(k, _)| k == key).map(|(_, value)| value),
            _ => None,
        }
    }

    pub fn as_str(&self) -> Option<&str> {
        match self {
            Node::String(text) => Some(text),
            _ => None,
        }
    }

    /// Integer value; doubles with an exact integer value are accepted too.
    pub fn as_i64(&self) -> Option<i64> {
        match *self {
            Node::Int64(value) => Some(value),
            Node::Double(value) if value.fract() == 0.0 && value.is_finite() => Some(value as i64),
            _ => None,
        }
    }

    /// Floating point value; integers are widened.
    pub fn as_f64(&self) -> Option<f64> {
        match *self {
            Node::Double(value) => Some(value),
            Node::Int64(value) => Some(value as f64),
            _ => None,
        }
    }

    pub fn as_bool(&self) -> Option<bool> {
        match *self {
            Node::Flag(value) => Some(value),
            _ => None,
        }
    }

    /// The elements of an array node; empty for any other kind.
    pub fn as_array(&self) -> &[Node] {
        match self {
            Node::Array(items) => items,
            _ => &[],
        }
    }

    /// Convenience accessors for map entries.
    pub fn str_field(&self, key: &str) -> Option<&str> {
        self.get(key).and_then(Node::as_str)
    }

    pub fn i64_field(&self, key: &str) -> Option<i64> {
        self.get(key).and_then(Node::as_i64)
    }

    pub fn f64_field(&self, key: &str) -> Option<f64> {
        self.get(key).and_then(Node::as_f64)
    }

    pub fn bool_field(&self, key: &str) -> Option<bool> {
        self.get(key).and_then(Node::as_bool)
    }

    /// Copy a node tree owned by libmpv into an owned value.
    ///
    /// # Safety
    ///
    /// `node` must be a valid `mpv_node` tree as produced by libmpv: string
    /// pointers are NUL-terminated, lists hold `num` valid elements, and the
    /// whole tree stays alive for the duration of the call.
    pub(crate) unsafe fn from_raw(node: &mpv_node) -> Node {
        // SAFETY (whole function): the caller guarantees a valid tree, so every
        // union field read matches `format` and every pointer is valid.
        unsafe {
            match node.format {
                MPV_FORMAT_STRING => Node::String(lossy_string(node.u.string)),
                MPV_FORMAT_FLAG => Node::Flag(node.u.flag != 0),
                MPV_FORMAT_INT64 => Node::Int64(node.u.int64),
                MPV_FORMAT_DOUBLE => Node::Double(node.u.double_),
                MPV_FORMAT_NODE_ARRAY => {
                    let list = node.u.list;
                    if list.is_null() {
                        return Node::Array(Vec::new());
                    }
                    let list = &*list;
                    Node::Array(list_values(list).iter().map(|item| Node::from_raw(item)).collect())
                }
                MPV_FORMAT_NODE_MAP => {
                    let list = node.u.list;
                    if list.is_null() {
                        return Node::Map(Vec::new());
                    }
                    let list = &*list;
                    let values = list_values(list);
                    let keys: &[*mut c_char] =
                        if list.keys.is_null() { &[] } else { std::slice::from_raw_parts(list.keys, values.len()) };
                    Node::Map(
                        keys.iter()
                            .zip(values)
                            .map(|(key, value)| (lossy_string(*key), Node::from_raw(value)))
                            .collect(),
                    )
                }
                MPV_FORMAT_BYTE_ARRAY => {
                    let array = node.u.ba;
                    if array.is_null() || (*array).data.is_null() {
                        return Node::ByteArray(Vec::new());
                    }
                    let array = &*array;
                    Node::ByteArray(std::slice::from_raw_parts(array.data.cast::<u8>(), array.size).to_vec())
                }
                _ => Node::None,
            }
        }
    }
}

/// # Safety
/// `list.values` must point to `list.num` valid nodes (or be null).
unsafe fn list_values(list: &mpv_node_list) -> &[mpv_node] {
    if list.values.is_null() || list.num <= 0 {
        &[]
    } else {
        // SAFETY: guaranteed by the caller.
        unsafe { std::slice::from_raw_parts(list.values, list.num as usize) }
    }
}

/// # Safety
/// `text` must be null or point to a NUL-terminated string.
pub(crate) unsafe fn lossy_string(text: *const c_char) -> String {
    if text.is_null() {
        String::new()
    } else {
        // SAFETY: guaranteed by the caller.
        unsafe { CStr::from_ptr(text) }.to_string_lossy().into_owned()
    }
}

impl From<&str> for Node {
    fn from(value: &str) -> Self {
        Node::String(value.to_owned())
    }
}

impl From<String> for Node {
    fn from(value: String) -> Self {
        Node::String(value)
    }
}

impl From<bool> for Node {
    fn from(value: bool) -> Self {
        Node::Flag(value)
    }
}

impl From<i64> for Node {
    fn from(value: i64) -> Self {
        Node::Int64(value)
    }
}

impl From<f64> for Node {
    fn from(value: f64) -> Self {
        Node::Double(value)
    }
}

/// A C-compatible copy of a [`Node`].
///
/// All memory the C tree points into is owned by this struct and kept in
/// heap allocations that never move, so moving a `RawNode` keeps the tree
/// valid.
pub(crate) struct RawNode {
    root: mpv_node,
    strings: Vec<CString>,
    // Boxed so the C tree's pointers stay valid when the vectors grow.
    #[allow(clippy::vec_box)]
    lists: Vec<Box<mpv_node_list>>,
    values: Vec<Box<[mpv_node]>>,
    keys: Vec<Box<[*mut c_char]>>,
    #[allow(clippy::vec_box)]
    byte_arrays: Vec<Box<mpv_byte_array>>,
    byte_data: Vec<Box<[u8]>>,
}

impl RawNode {
    pub(crate) fn new(node: &Node) -> Result<RawNode, NulError> {
        let mut raw = RawNode {
            root: empty_node(),
            strings: Vec::new(),
            lists: Vec::new(),
            values: Vec::new(),
            keys: Vec::new(),
            byte_arrays: Vec::new(),
            byte_data: Vec::new(),
        };
        raw.root = raw.build(node)?;
        Ok(raw)
    }

    pub(crate) fn as_mut_ptr(&mut self) -> *mut mpv_node {
        &raw mut self.root
    }

    fn intern(&mut self, text: &str) -> Result<*mut c_char, NulError> {
        let owned = CString::new(text)?;
        let pointer = owned.as_ptr().cast_mut();
        self.strings.push(owned);
        Ok(pointer)
    }

    fn build(&mut self, node: &Node) -> Result<mpv_node, NulError> {
        Ok(match node {
            Node::None => empty_node(),
            Node::String(text) => mpv_node { u: mpv_node_u { string: self.intern(text)? }, format: MPV_FORMAT_STRING },
            Node::Flag(value) => mpv_node { u: mpv_node_u { flag: c_int::from(*value) }, format: MPV_FORMAT_FLAG },
            Node::Int64(value) => mpv_node { u: mpv_node_u { int64: *value }, format: MPV_FORMAT_INT64 },
            Node::Double(value) => mpv_node { u: mpv_node_u { double_: *value }, format: MPV_FORMAT_DOUBLE },
            Node::Array(items) => {
                let values = items.iter().map(|item| self.build(item)).collect::<Result<Vec<_>, _>>()?;
                let list = self.store_list(values, None);
                mpv_node { u: mpv_node_u { list }, format: MPV_FORMAT_NODE_ARRAY }
            }
            Node::Map(entries) => {
                let mut keys = Vec::with_capacity(entries.len());
                let mut values = Vec::with_capacity(entries.len());
                for (key, value) in entries {
                    keys.push(self.intern(key)?);
                    values.push(self.build(value)?);
                }
                let list = self.store_list(values, Some(keys));
                mpv_node { u: mpv_node_u { list }, format: MPV_FORMAT_NODE_MAP }
            }
            Node::ByteArray(bytes) => {
                let mut data: Box<[u8]> = bytes.clone().into_boxed_slice();
                let mut array = Box::new(mpv_byte_array { data: data.as_mut_ptr().cast::<c_void>(), size: data.len() });
                let pointer: *mut mpv_byte_array = &raw mut *array;
                self.byte_data.push(data);
                self.byte_arrays.push(array);
                mpv_node { u: mpv_node_u { ba: pointer }, format: MPV_FORMAT_BYTE_ARRAY }
            }
        })
    }

    fn store_list(&mut self, values: Vec<mpv_node>, keys: Option<Vec<*mut c_char>>) -> *mut mpv_node_list {
        let mut values = values.into_boxed_slice();
        let num = values.len() as c_int;
        let values_ptr = if values.is_empty() { ptr::null_mut() } else { values.as_mut_ptr() };
        let keys_ptr = match keys {
            Some(keys) => {
                let mut keys = keys.into_boxed_slice();
                let pointer = if keys.is_empty() { ptr::null_mut() } else { keys.as_mut_ptr() };
                self.keys.push(keys);
                pointer
            }
            None => ptr::null_mut(),
        };
        let mut list = Box::new(mpv_node_list { num, values: values_ptr, keys: keys_ptr });
        let pointer: *mut mpv_node_list = &raw mut *list;
        self.values.push(values);
        self.lists.push(list);
        pointer
    }
}

fn empty_node() -> mpv_node {
    mpv_node { u: mpv_node_u { int64: 0 }, format: MPV_FORMAT_NONE }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Node {
        Node::map([
            ("name", Node::from("loadfile")),
            ("url", Node::from("/tmp/movie ąę.mkv")),
            ("flags", Node::from("replace")),
            ("pause", Node::from(false)),
            ("start", Node::from(12.5)),
            ("index", Node::from(-1_i64)),
            ("list", Node::Array(vec![Node::from(1_i64), Node::None, Node::Array(Vec::new())])),
            ("bytes", Node::ByteArray(vec![0, 1, 2, 255])),
            ("empty", Node::Map(Vec::new())),
        ])
    }

    #[test]
    fn raw_node_round_trips() {
        let original = sample();
        let mut raw = RawNode::new(&original).expect("no interior NUL");
        // SAFETY: `raw` owns a complete, valid tree built above.
        let copy = unsafe { Node::from_raw(&*raw.as_mut_ptr()) };
        assert_eq!(copy, original);
    }

    #[test]
    fn raw_node_survives_moves() {
        let original = sample();
        let raw = RawNode::new(&original).unwrap();
        let mut moved = Box::new(raw);
        // SAFETY: as above; the tree's allocations do not move with the struct.
        let copy = unsafe { Node::from_raw(&*moved.as_mut_ptr()) };
        assert_eq!(copy, original);
    }

    #[test]
    fn interior_nul_is_rejected() {
        assert!(RawNode::new(&Node::from("bad\0name")).is_err());
    }

    #[test]
    fn accessors_convert_numbers() {
        let node = Node::map([("w", Node::Int64(1920)), ("fps", Node::Double(23.976)), ("whole", Node::Double(3.0))]);
        assert_eq!(node.i64_field("w"), Some(1920));
        assert_eq!(node.f64_field("w"), Some(1920.0));
        assert_eq!(node.i64_field("whole"), Some(3));
        assert_eq!(node.i64_field("fps"), None);
        assert_eq!(node.str_field("missing"), None);
        assert!(Node::None.as_array().is_empty());
    }
}
