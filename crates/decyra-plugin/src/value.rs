//! Values of inputs, outputs and parameters, and their flat form on the wire.

use crate::bindings::decyra::plugin::types::{Field, Node};

/// Deepest nesting a value may have on the wire.
const MAX_DEPTH: usize = 128;

/// A typed value.
#[derive(Debug, Clone, PartialEq, Default)]
pub enum Value {
    /// No value.
    #[default]
    Absent,
    /// A number (f64).
    Number(f64),
    /// A text.
    Text(String),
    /// A boolean.
    Bool(bool),
    /// Numbers as one block.
    Vector(Vec<f64>),
    /// Items of any kind.
    List(Vec<Value>),
    /// Named fields, in order.
    Record(Vec<(String, Value)>),
}

impl Value {
    /// True for [`Value::Absent`].
    #[must_use]
    pub fn is_absent(&self) -> bool {
        matches!(self, Self::Absent)
    }

    /// The number, if this is one.
    #[must_use]
    pub fn as_number(&self) -> Option<f64> {
        match self {
            Self::Number(x) => Some(*x),
            _ => None,
        }
    }

    /// The text, if this is one.
    #[must_use]
    pub fn as_text(&self) -> Option<&str> {
        match self {
            Self::Text(text) => Some(text),
            _ => None,
        }
    }

    /// The boolean, if this is one.
    #[must_use]
    pub fn as_bool(&self) -> Option<bool> {
        match self {
            Self::Bool(flag) => Some(*flag),
            _ => None,
        }
    }

    /// The numbers, if this is a vector.
    #[must_use]
    pub fn as_vector(&self) -> Option<&[f64]> {
        match self {
            Self::Vector(numbers) => Some(numbers),
            _ => None,
        }
    }

    /// The items, if this is a list.
    #[must_use]
    pub fn as_list(&self) -> Option<&[Value]> {
        match self {
            Self::List(items) => Some(items),
            _ => None,
        }
    }

    /// The first field called `name`, if this is a record that has one.
    #[must_use]
    pub fn field(&self, name: &str) -> Option<&Value> {
        match self {
            Self::Record(fields) => fields.iter().find(|(n, _)| n == name).map(|(_, v)| v),
            _ => None,
        }
    }

    /// The value as wire nodes: the root first, children after their parent.
    #[must_use]
    pub fn to_nodes(&self) -> Vec<Node> {
        let mut nodes = Vec::new();
        push(self, &mut nodes);
        nodes
    }

    /// A value from wire nodes. Children must come after their parent.
    pub fn from_nodes(nodes: &[Node]) -> Result<Self, String> {
        if nodes.is_empty() {
            return Ok(Self::Absent);
        }
        read(nodes, 0, 0)
    }
}

fn push(value: &Value, nodes: &mut Vec<Node>) -> u32 {
    let index = nodes.len();
    nodes.push(Node::Absent);
    let node = match value {
        Value::Absent => Node::Absent,
        Value::Number(x) => Node::Number(*x),
        Value::Text(text) => Node::Text(text.clone()),
        Value::Bool(flag) => Node::Boolean(*flag),
        Value::Vector(numbers) => Node::Vector(numbers.clone()),
        Value::List(items) => Node::List(items.iter().map(|item| push(item, nodes)).collect()),
        Value::Record(fields) => Node::Record(
            fields
                .iter()
                .map(|(name, v)| Field {
                    name: name.clone(),
                    node: push(v, nodes),
                })
                .collect(),
        ),
    };
    nodes[index] = node;
    u32::try_from(index).unwrap_or(u32::MAX)
}

fn read(nodes: &[Node], index: usize, depth: usize) -> Result<Value, String> {
    if depth > MAX_DEPTH {
        return Err(format!("value nested deeper than {MAX_DEPTH}"));
    }
    let child = |at: u32| -> Result<Value, String> {
        let at = at as usize;
        if at <= index || at >= nodes.len() {
            return Err(format!("node {index} points to node {at}"));
        }
        read(nodes, at, depth + 1)
    };
    Ok(match &nodes[index] {
        Node::Absent => Value::Absent,
        Node::Number(x) => Value::Number(*x),
        Node::Text(text) => Value::Text(text.clone()),
        Node::Boolean(flag) => Value::Bool(*flag),
        Node::Vector(numbers) => Value::Vector(numbers.clone()),
        Node::List(items) => Value::List(
            items
                .iter()
                .map(|at| child(*at))
                .collect::<Result<_, _>>()?,
        ),
        Node::Record(fields) => Value::Record(
            fields
                .iter()
                .map(|f| Ok((f.name.clone(), child(f.node)?)))
                .collect::<Result<_, String>>()?,
        ),
    })
}

impl From<f64> for Value {
    fn from(x: f64) -> Self {
        Self::Number(x)
    }
}

impl From<bool> for Value {
    fn from(flag: bool) -> Self {
        Self::Bool(flag)
    }
}

impl From<String> for Value {
    fn from(text: String) -> Self {
        Self::Text(text)
    }
}

impl From<&str> for Value {
    fn from(text: &str) -> Self {
        Self::Text(text.to_owned())
    }
}

impl From<Vec<f64>> for Value {
    fn from(numbers: Vec<f64>) -> Self {
        Self::Vector(numbers)
    }
}

impl<T: Into<Value>> From<Option<T>> for Value {
    fn from(value: Option<T>) -> Self {
        value.map_or(Self::Absent, Into::into)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nested_values_survive_the_wire() {
        let value = Value::Record(vec![
            ("a".into(), Value::Number(1.5)),
            (
                "b".into(),
                Value::List(vec![Value::Text("x".into()), Value::Vector(vec![1.0, 2.0])]),
            ),
            ("c".into(), Value::Absent),
        ]);
        assert_eq!(Value::from_nodes(&value.to_nodes()), Ok(value));
    }

    #[test]
    fn backward_or_dangling_indices_are_refused() {
        let cycle = [Node::List(vec![0])];
        assert!(Value::from_nodes(&cycle).is_err());
        let dangling = [Node::List(vec![3])];
        assert!(Value::from_nodes(&dangling).is_err());
        assert_eq!(Value::from_nodes(&[]), Ok(Value::Absent));
    }
}
