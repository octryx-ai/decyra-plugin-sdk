//! A block's contract: name, version, typed inputs, outputs and parameters.

use crate::Kind;
use crate::Value;
use crate::bindings::exports::decyra::plugin::block as wire;

/// An input, output or parameter.
#[derive(Debug, Clone)]
pub struct Port {
    /// Name, unique among the block's ports of one direction.
    pub name: String,
    /// Declared kind.
    pub kind: Kind,
    /// May be absent (inputs, outputs) or left out (parameters).
    pub optional: bool,
    /// One line for people.
    pub doc: String,
}

/// The contract of one block.
#[derive(Debug, Clone)]
pub struct Contract {
    /// Kebab case, unique within the plugin.
    pub name: String,
    /// Semantic version of the block's behaviour.
    pub version: String,
    /// One paragraph for people.
    pub doc: String,
    /// Inputs, in wire order.
    pub inputs: Vec<Port>,
    /// Outputs, in wire order.
    pub outputs: Vec<Port>,
    /// Parameters, in wire order.
    pub params: Vec<Port>,
}

fn port(name: &str, kind: Kind, optional: bool, doc: &str) -> Port {
    Port {
        name: name.to_owned(),
        kind,
        optional,
        doc: doc.to_owned(),
    }
}

impl Contract {
    /// A contract without ports.
    #[must_use]
    pub fn new(name: &str, version: &str, doc: &str) -> Self {
        Self {
            name: name.to_owned(),
            version: version.to_owned(),
            doc: doc.to_owned(),
            inputs: Vec::new(),
            outputs: Vec::new(),
            params: Vec::new(),
        }
    }

    /// Adds a required input.
    #[must_use]
    pub fn input(mut self, name: &str, kind: Kind, doc: &str) -> Self {
        self.inputs.push(port(name, kind, false, doc));
        self
    }

    /// Adds an input that may be absent.
    #[must_use]
    pub fn optional_input(mut self, name: &str, kind: Kind, doc: &str) -> Self {
        self.inputs.push(port(name, kind, true, doc));
        self
    }

    /// Adds an output the block always sets.
    #[must_use]
    pub fn output(mut self, name: &str, kind: Kind, doc: &str) -> Self {
        self.outputs.push(port(name, kind, false, doc));
        self
    }

    /// Adds an output the block may leave absent.
    #[must_use]
    pub fn optional_output(mut self, name: &str, kind: Kind, doc: &str) -> Self {
        self.outputs.push(port(name, kind, true, doc));
        self
    }

    /// Adds a required parameter.
    #[must_use]
    pub fn param(mut self, name: &str, kind: Kind, doc: &str) -> Self {
        self.params.push(port(name, kind, false, doc));
        self
    }

    /// Adds a parameter the configuration may leave out.
    #[must_use]
    pub fn optional_param(mut self, name: &str, kind: Kind, doc: &str) -> Self {
        self.params.push(port(name, kind, true, doc));
        self
    }

    pub(crate) fn to_wire(&self) -> wire::Contract {
        let ports = |ports: &[Port]| {
            ports
                .iter()
                .map(|p| wire::Port {
                    name: p.name.clone(),
                    kind: p.kind,
                    optional: p.optional,
                    doc: p.doc.clone(),
                })
                .collect()
        };
        wire::Contract {
            name: self.name.clone(),
            version: self.version.clone(),
            doc: self.doc.clone(),
            inputs: ports(&self.inputs),
            outputs: ports(&self.outputs),
            params: ports(&self.params),
        }
    }
}

/// True when `value` may stand where `kind` is declared.
#[must_use]
pub fn fits(kind: Kind, value: &Value) -> bool {
    matches!(
        (kind, value),
        (Kind::Any, _)
            | (Kind::Number, Value::Number(_))
            | (Kind::Text, Value::Text(_))
            | (Kind::Boolean, Value::Bool(_))
            | (Kind::Vector, Value::Vector(_))
            | (Kind::List, Value::List(_))
            | (Kind::Record, Value::Record(_))
    )
}

/// The kebab-case name of a kind, as in WIT and manifests.
#[must_use]
pub fn kind_name(kind: Kind) -> &'static str {
    match kind {
        Kind::Number => "number",
        Kind::Text => "text",
        Kind::Boolean => "boolean",
        Kind::List => "list",
        Kind::Vector => "vector",
        Kind::Record => "record",
        Kind::Any => "any",
    }
}
