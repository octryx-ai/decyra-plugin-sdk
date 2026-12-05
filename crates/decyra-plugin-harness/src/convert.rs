//! Values between the wire (nodes), the SDK ([`Value`]) and JSON fixtures.

use decyra_plugin::Value;
use decyra_plugin_manifest::Kind;
use serde_json::{Map, Number, Value as Json};

use crate::bindings::{Field, Node};

/// Wire nodes of a value: the root first, children after their parent.
pub(crate) fn to_nodes(value: &Value) -> Vec<Node> {
    let mut nodes = Vec::new();
    push(value, &mut nodes);
    nodes
}

fn push(value: &Value, nodes: &mut Vec<Node>) -> u32 {
    let index = nodes.len();
    nodes.push(Node::Absent);
    nodes[index] = match value {
        Value::Absent => Node::Absent,
        Value::Number(x) => Node::Number(*x),
        Value::Text(t) => Node::Text(t.clone()),
        Value::Bool(b) => Node::Boolean(*b),
        Value::Vector(v) => Node::Vector(v.clone()),
        Value::List(items) => Node::List(items.iter().map(|i| push(i, nodes)).collect()),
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
    u32::try_from(index).unwrap_or(u32::MAX)
}

/// A value from wire nodes; children must come after their parent.
pub(crate) fn from_nodes(nodes: &[Node]) -> Result<Value, String> {
    if nodes.is_empty() {
        return Ok(Value::Absent);
    }
    read(nodes, 0, 0)
}

fn read(nodes: &[Node], index: usize, depth: usize) -> Result<Value, String> {
    if depth > 128 {
        return Err("value nested deeper than 128".into());
    }
    let child = |at: u32| {
        let at = at as usize;
        if at <= index || at >= nodes.len() {
            return Err(format!("node {index} points to node {at}"));
        }
        read(nodes, at, depth + 1)
    };
    Ok(match &nodes[index] {
        Node::Absent => Value::Absent,
        Node::Number(x) => Value::Number(*x),
        Node::Text(t) => Value::Text(t.clone()),
        Node::Boolean(b) => Value::Bool(*b),
        Node::Vector(v) => Value::Vector(v.clone()),
        Node::List(items) => {
            Value::List(items.iter().map(|i| child(*i)).collect::<Result<_, _>>()?)
        }
        Node::Record(fields) => Value::Record(
            fields
                .iter()
                .map(|f| Ok((f.name.clone(), child(f.node)?)))
                .collect::<Result<_, String>>()?,
        ),
    })
}

/// A value from JSON, shaped by the declared `kind`. `null` is absent;
/// numbers may be written `"NaN"`, `"inf"` or `"-inf"`.
pub fn from_json(json: &Json, kind: Kind) -> Result<Value, String> {
    let wrong = || format!("{json} is not a {kind:?}").to_lowercase();
    Ok(match (kind, json) {
        (_, Json::Null) => Value::Absent,
        (Kind::Number, _) | (Kind::Any, Json::Number(_)) => {
            Value::Number(number(json).ok_or_else(wrong)?)
        }
        (Kind::Text | Kind::Any, Json::String(t)) => Value::Text(t.clone()),
        (Kind::Boolean | Kind::Any, Json::Bool(b)) => Value::Bool(*b),
        (Kind::Vector, Json::Array(items)) => Value::Vector(
            items
                .iter()
                .map(number)
                .collect::<Option<_>>()
                .ok_or_else(wrong)?,
        ),
        (Kind::List | Kind::Any, Json::Array(items)) => Value::List(
            items
                .iter()
                .map(|i| from_json(i, Kind::Any))
                .collect::<Result<_, _>>()?,
        ),
        (Kind::Record | Kind::Any, Json::Object(map)) => Value::Record(
            map.iter()
                .map(|(k, v)| Ok((k.clone(), from_json(v, Kind::Any)?)))
                .collect::<Result<_, String>>()?,
        ),
        _ => return Err(wrong()),
    })
}

fn number(json: &Json) -> Option<f64> {
    match json {
        Json::Number(n) => n.as_f64(),
        Json::String(s) => match s.as_str() {
            "NaN" => Some(f64::NAN),
            "inf" => Some(f64::INFINITY),
            "-inf" => Some(f64::NEG_INFINITY),
            _ => None,
        },
        _ => None,
    }
}

/// A value as JSON, for reports; non-finite numbers as text.
#[must_use]
pub fn to_json(value: &Value) -> Json {
    let num =
        |x: f64| Number::from_f64(x).map_or_else(|| Json::String(format!("{x}")), Json::Number);
    match value {
        Value::Absent => Json::Null,
        Value::Number(x) => num(*x),
        Value::Text(t) => Json::String(t.clone()),
        Value::Bool(b) => Json::Bool(*b),
        Value::Vector(v) => Json::Array(v.iter().map(|x| num(*x)).collect()),
        Value::List(items) => Json::Array(items.iter().map(to_json).collect()),
        Value::Record(fields) => Json::Object(
            fields
                .iter()
                .map(|(k, v)| (k.clone(), to_json(v)))
                .collect::<Map<_, _>>(),
        ),
    }
}

/// True when two values are equal; numbers bit for bit (any NaN equals
/// any NaN), or within `tolerance` when it is above zero.
#[must_use]
pub fn same(a: &Value, b: &Value, tolerance: f64) -> bool {
    let num = |x: f64, y: f64| {
        x.to_bits() == y.to_bits()
            || (x.is_nan() && y.is_nan())
            || (tolerance > 0.0 && (x - y).abs() <= tolerance)
    };
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => num(*x, *y),
        (Value::Vector(x), Value::Vector(y)) => {
            x.len() == y.len() && x.iter().zip(y).all(|(x, y)| num(*x, *y))
        }
        (Value::List(x), Value::List(y)) => {
            x.len() == y.len() && x.iter().zip(y).all(|(x, y)| same(x, y, tolerance))
        }
        (Value::Record(x), Value::Record(y)) => {
            x.len() == y.len()
                && x.iter()
                    .zip(y)
                    .all(|((k, x), (l, y))| k == l && same(x, y, tolerance))
        }
        _ => a == b,
    }
}
