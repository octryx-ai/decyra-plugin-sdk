//! Fixture files: what the fake host holds, and cases with expected outputs.
//!
//! ```yaml
//! tables:
//!   rates: {"7": {p: 0.5}}
//! sources:
//!   profiles: {k1: {seen: 3}}
//! secrets: {token: Bearer abc}
//! http:
//!   - {method: GET, url: "https://api.example/v1/x", headers: {authorization: Bearer abc}, body: "ok"}
//! grants: [table:rates]          # optional; default: all of the above
//! limits: {memoryMb: 16, fuel: 1000000}
//! cases:
//!   - name: known key
//!     block: lookup
//!     inputs: {key: "7"}
//!     params: {table: rates, column: p}
//!     expect: {number: 0.5}
//!   - name: not granted
//!     block: lookup
//!     inputs: {key: "7"}
//!     params: {table: other, column: p}
//!     failure: not-granted
//! ```

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::path::Path;
use std::sync::Arc;

use decyra_plugin::Value;
use decyra_plugin_manifest::{Kind, PortSpec, Problem};
use serde::Deserialize;
use serde_json::{Map, Value as Json};

use crate::convert::{from_json, same, to_json};
use crate::host::{Exchange, Grants, Host};
use crate::plugin::{Limits, Plugin};
use crate::table::Table;

/// A fixture file.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Fixture {
    /// Granted capabilities; default: every table, source, secret and URL declared here.
    #[serde(default)]
    pub grants: Option<Vec<String>>,
    /// Bounds of each call.
    #[serde(default)]
    pub limits: Option<LimitSpec>,
    /// Tables: name, then row key, then column, then cell.
    #[serde(default)]
    pub tables: BTreeMap<String, Map<String, Json>>,
    /// Sources: name, then key, then record.
    #[serde(default)]
    pub sources: BTreeMap<String, BTreeMap<String, Json>>,
    /// Secret values by name.
    #[serde(default)]
    pub secrets: BTreeMap<String, String>,
    /// Canned HTTP exchanges.
    #[serde(default)]
    pub http: Vec<Exchange>,
    /// The cases, run in order on one instance.
    pub cases: Vec<Case>,
}

/// Bounds of each call.
#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct LimitSpec {
    /// Linear memory in MB.
    pub memory_mb: Option<u32>,
    /// Fuel per call.
    pub fuel: Option<u64>,
}

/// One call and what it must give.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Case {
    /// Shown in reports.
    pub name: String,
    /// Block name.
    pub block: String,
    /// Inputs by name.
    #[serde(default)]
    pub inputs: BTreeMap<String, Json>,
    /// Parameters by name.
    #[serde(default)]
    pub params: BTreeMap<String, Json>,
    /// Outputs that must match; others are not checked.
    #[serde(default)]
    pub expect: BTreeMap<String, Json>,
    /// The failure code the call must end with, instead of outputs.
    #[serde(default)]
    pub failure: Option<String>,
    /// Allowed absolute difference of numbers; 0 means bit for bit.
    #[serde(default)]
    pub tolerance: f64,
}

/// The outcome of a fixture: one line per case.
#[derive(Debug, Clone, Default)]
pub struct Report {
    /// Case name and why it failed, if it did.
    pub cases: Vec<(String, Option<String>)>,
}

impl Report {
    /// True when every case passed.
    #[must_use]
    pub fn passed(&self) -> bool {
        self.cases.iter().all(|(_, why)| why.is_none())
    }
}

impl fmt::Display for Report {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (name, why) in &self.cases {
            match why {
                None => writeln!(f, "ok    {name}")?,
                Some(why) => writeln!(f, "FAIL  {name}: {why}")?,
            }
        }
        let failed = self.cases.iter().filter(|(_, why)| why.is_some()).count();
        write!(f, "{} cases, {failed} failed", self.cases.len())
    }
}

impl Fixture {
    /// Reads a fixture file.
    pub fn from_file(path: &Path) -> Result<Self, Problem> {
        let text = std::fs::read_to_string(path)
            .map_err(|e| Problem::new("unreadable", format!("{}: {e}", path.display())))?;
        serde_saphyr::from_str(&text)
            .map_err(|e| Problem::new("invalid-fixture", format!("{}: {e}", path.display())))
    }

    /// The bounds the fixture asks for.
    #[must_use]
    pub fn limits(&self) -> Limits {
        let mut limits = Limits::default();
        if let Some(spec) = self.limits {
            limits.memory_mb = spec.memory_mb.unwrap_or(limits.memory_mb);
            limits.fuel = spec.fuel.unwrap_or(limits.fuel);
        }
        limits
    }

    /// The fake host the fixture declares.
    pub fn host(&self) -> Result<Host, Problem> {
        let mut host = Host::default();
        for (name, rows) in &self.tables {
            let table = Table::from_json(rows)
                .map_err(|e| Problem::new("invalid-fixture", format!("table {name}: {e}")))?;
            host.tables.insert(name.clone(), Arc::new(table));
        }
        for (name, records) in &self.sources {
            let records = records
                .iter()
                .map(|(k, v)| Ok((k.clone(), from_json(v, Kind::Any)?)))
                .collect::<Result<BTreeMap<_, _>, String>>()
                .map_err(|e| Problem::new("invalid-fixture", format!("source {name}: {e}")))?;
            host.sources.insert(name.clone(), records);
        }
        host.secrets = self.secrets.clone().into_iter().collect();
        host.exchanges.clone_from(&self.http);
        host.grants = Grants(
            self.grants
                .clone()
                .map_or_else(|| self.everything(), |g| g.into_iter().collect()),
        );
        Ok(host)
    }

    fn everything(&self) -> BTreeSet<String> {
        let tables = self.tables.keys().map(|n| format!("table:{n}"));
        let sources = self.sources.keys().map(|n| format!("source:{n}"));
        let secrets = self.secrets.keys().map(|n| format!("secret:{n}"));
        let urls = self.http.iter().map(|e| format!("http:{}", e.url));
        tables.chain(sources).chain(secrets).chain(urls).collect()
    }

    /// Runs every case on `plugin`, in order.
    pub fn run(&self, plugin: &mut Plugin) -> Report {
        let cases = self
            .cases
            .iter()
            .map(|case| (case.name.clone(), check(case, plugin).err()))
            .collect();
        Report { cases }
    }
}

fn check(case: &Case, plugin: &mut Plugin) -> Result<(), String> {
    let spec = plugin
        .blocks()
        .iter()
        .find(|b| b.name == case.block)
        .cloned()
        .ok_or_else(|| format!("no block '{}'", case.block))?;
    let inputs = values(&spec.inputs, &case.inputs)?;
    let params = values(&spec.params, &case.params)?;
    let answer = plugin.run(&case.block, &inputs, &params);
    match (&case.failure, answer) {
        (Some(code), Err(f)) if *code == f.code => Ok(()),
        (Some(code), Err(f)) => Err(format!(
            "failed with {}: {}, expected {code}",
            f.code, f.message
        )),
        (Some(code), Ok(_)) => Err(format!("succeeded, expected failure {code}")),
        (None, Err(f)) => Err(format!("failed with {}: {}", f.code, f.message)),
        (None, Ok(outputs)) => compare(&spec.outputs, &case.expect, &outputs, case.tolerance),
    }
}

fn values(
    ports: &[PortSpec],
    given: &BTreeMap<String, Json>,
) -> Result<BTreeMap<String, Value>, String> {
    given
        .iter()
        .map(|(name, json)| {
            let kind = ports
                .iter()
                .find(|p| &p.name == name)
                .map_or(Kind::Any, |p| p.kind);
            // A value that does not fit goes as it is: the plugin must refuse it.
            let value = from_json(json, kind).or_else(|_| from_json(json, Kind::Any));
            Ok((name.clone(), value.map_err(|e| format!("'{name}': {e}"))?))
        })
        .collect()
}

fn compare(
    ports: &[PortSpec],
    expect: &BTreeMap<String, Json>,
    got: &BTreeMap<String, Value>,
    tolerance: f64,
) -> Result<(), String> {
    for (name, json) in expect {
        let kind = ports
            .iter()
            .find(|p| &p.name == name)
            .map(|p| p.kind)
            .ok_or_else(|| format!("no output '{name}'"))?;
        let want = from_json(json, kind).map_err(|e| format!("expected '{name}': {e}"))?;
        let have = got.get(name).cloned().unwrap_or_default();
        if !same(&want, &have, tolerance) {
            return Err(format!(
                "output '{name}': expected {}, got {}",
                to_json(&want),
                to_json(&have)
            ));
        }
    }
    Ok(())
}
