//! The plugin manifest `plugin.yaml`: what a plugin is, which blocks it
//! has and which capabilities it needs, pinned to its component by SHA-256.
//!
//! ```yaml
//! name: rarity
//! version: 1.0.0
//! wit: decyra:plugin@1.0.0
//! component: rarity.wasm
//! sha256: 3f1c…
//! license: Apache-2.0
//! capabilities: [tables, math]
//! blocks:
//!   - name: lookup
//!     version: 1.0.0
//!     doc: A number from a keyed table, with a fallback.
//!     inputs: [{name: x, kind: number}]
//!     outputs: [{name: value, kind: number}]
//!     params: [{name: table, kind: text}, {name: column, kind: text}]
//! ```

#![forbid(unsafe_code)]

mod check;
mod wit;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

pub use check::{CAPABILITIES, Problem, sha256_hex};
pub use wit::WitVersion;

/// A plugin manifest.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Manifest {
    /// Kebab case, e.g. `rarity`. Pipelines refer to `name@version`.
    pub name: String,
    /// Semantic version of the plugin.
    pub version: String,
    /// The WIT package and version the component implements, e.g.
    /// `decyra:plugin@1.0.0`.
    pub wit: String,
    /// The component file, relative to the manifest.
    pub component: String,
    /// SHA-256 of the component file, lower-case hex.
    pub sha256: String,
    /// SPDX license expression.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub license: Option<String>,
    /// Capability interfaces the component imports: `tables`, `source`,
    /// `http`, `secret`, `math`. Which tables, sources, targets and secrets
    /// it may use is granted per pipeline.
    #[serde(default)]
    pub capabilities: Vec<String>,
    /// The blocks, in the order the component describes them.
    pub blocks: Vec<BlockSpec>,
}

/// The contract of one block.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct BlockSpec {
    /// Kebab case, unique within the plugin.
    pub name: String,
    /// Semantic version of the block's behaviour.
    pub version: String,
    /// One paragraph for people.
    #[serde(default)]
    pub doc: String,
    /// Inputs, in wire order.
    #[serde(default)]
    pub inputs: Vec<PortSpec>,
    /// Outputs, in wire order.
    #[serde(default)]
    pub outputs: Vec<PortSpec>,
    /// Parameters, in wire order.
    #[serde(default)]
    pub params: Vec<PortSpec>,
}

/// An input, output or parameter.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PortSpec {
    /// Name, unique among the ports of one direction.
    pub name: String,
    /// Declared kind.
    pub kind: Kind,
    /// May be absent (inputs, outputs) or left out (parameters).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub optional: bool,
    /// One line for people.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub doc: String,
}

/// The kind of a value.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    /// A number (f64).
    Number,
    /// A text.
    Text,
    /// A boolean.
    Boolean,
    /// Items of any kind.
    List,
    /// Numbers as one block.
    Vector,
    /// Named fields.
    Record,
    /// Any kind.
    Any,
}

impl Manifest {
    /// Reads a manifest from YAML and checks it.
    pub fn from_yaml(text: &str) -> Result<Self, Problem> {
        let manifest: Self =
            serde_saphyr::from_str(text).map_err(|e| Problem::new("invalid-manifest", e))?;
        manifest.check()?;
        Ok(manifest)
    }

    /// The manifest as YAML.
    pub fn to_yaml(&self) -> Result<String, Problem> {
        serde_saphyr::to_string(self).map_err(|e| Problem::new("invalid-manifest", e))
    }

    /// The WIT version the component implements.
    pub fn wit_version(&self) -> Result<WitVersion, Problem> {
        WitVersion::parse(&self.wit)
    }

    /// `name@version`, how pipelines refer to the plugin.
    #[must_use]
    pub fn reference(&self) -> String {
        format!("{}@{}", self.name, self.version)
    }
}

/// The JSON Schema of `plugin.yaml`, for editors and checks.
#[must_use]
pub fn schema() -> serde_json::Value {
    serde_json::to_value(schemars::schema_for!(Manifest)).unwrap_or_default()
}
