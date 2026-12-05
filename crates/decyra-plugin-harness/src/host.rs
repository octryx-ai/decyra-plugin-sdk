//! The fake host: tables, sources, secrets and canned HTTP exchanges, with
//! grants checked as the platform checks them.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::Arc;

use decyra_plugin::Value;
use serde::Deserialize;

use crate::bindings::{WitFailure, decyra::plugin as wit};
use crate::convert::{from_nodes, to_nodes};
use crate::table::{Cell, Table};

/// Granted capabilities: `table:<name>`, `source:<name>`, `secret:<name>`,
/// `http:<url prefix>`.
#[derive(Debug, Clone, Default)]
pub struct Grants(pub BTreeSet<String>);

impl Grants {
    /// True when `kind:name` is granted (for `http`, a granted prefix of `name`).
    #[must_use]
    pub fn allows(&self, kind: &str, name: &str) -> bool {
        if kind == "http" {
            return self
                .0
                .iter()
                .any(|g| g.strip_prefix("http:").is_some_and(|p| name.starts_with(p)));
        }
        self.0.contains(&format!("{kind}:{name}"))
    }
}

/// A canned HTTP exchange: the request the plugin must send, the answer.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Exchange {
    /// Upper-case method.
    pub method: String,
    /// Full URL.
    pub url: String,
    /// Headers the request must carry, secrets filled in.
    #[serde(default)]
    pub headers: BTreeMap<String, String>,
    /// Status of the answer.
    #[serde(default = "ok")]
    pub status: u16,
    /// Body of the answer.
    #[serde(default)]
    pub body: String,
}

fn ok() -> u16 {
    200
}

/// A request a plugin sent, secrets filled in.
#[derive(Debug, Clone, PartialEq)]
pub struct HttpCall {
    /// Method.
    pub method: String,
    /// URL.
    pub url: String,
    /// Headers.
    pub headers: BTreeMap<String, String>,
}

/// What the plugin sees of the world.
#[derive(Debug, Clone, Default)]
pub struct Host {
    /// Tables by binding name.
    pub tables: HashMap<String, Arc<Table>>,
    /// Sources: name, then key, then record.
    pub sources: HashMap<String, BTreeMap<String, Value>>,
    /// Secret values by name.
    pub secrets: HashMap<String, String>,
    /// Canned HTTP exchanges.
    pub exchanges: Vec<Exchange>,
    /// What the plugin may use.
    pub grants: Grants,
    /// HTTP requests sent so far.
    pub calls: Vec<HttpCall>,
    opened: Vec<Arc<Table>>,
    handed: Vec<String>,
}

fn failure(code: &str, message: impl Into<String>) -> WitFailure {
    WitFailure {
        code: code.to_owned(),
        message: message.into(),
    }
}

fn not_granted(kind: &str, name: &str) -> WitFailure {
    failure(
        "not-granted",
        format!("{kind}:{name} is not granted to this plugin"),
    )
}

impl Host {
    fn cell(&self, table: u32, row: u32, column: u32) -> Option<&Cell> {
        self.opened.get(table as usize)?.cell(row, column)
    }

    fn vector(&self, table: u32, row: u32, column: u32) -> Option<&[f64]> {
        match self.cell(table, row, column)? {
            Cell::Vector(v) => Some(v),
            _ => None,
        }
    }
}

impl wit::types::Host for Host {}

impl wit::tables::Host for Host {
    fn open(&mut self, name: String) -> Result<u32, WitFailure> {
        if !self.grants.allows("table", &name) {
            return Err(not_granted("table", &name));
        }
        let table = self
            .tables
            .get(&name)
            .ok_or_else(|| failure("unknown-table", format!("no table '{name}'")))?;
        // The same table keeps its handle, however often it is opened.
        let at = match self.opened.iter().position(|t| Arc::ptr_eq(t, table)) {
            Some(at) => at,
            None => {
                self.opened.push(Arc::clone(table));
                self.opened.len() - 1
            }
        };
        Ok(u32::try_from(at).unwrap_or(u32::MAX))
    }

    fn column(&mut self, table: u32, name: String) -> Option<u32> {
        self.opened.get(table as usize)?.column(&name)
    }

    fn row(&mut self, table: u32, key: String) -> Option<u32> {
        self.opened.get(table as usize)?.row(&key)
    }

    fn number(&mut self, table: u32, row: u32, column: u32) -> Option<f64> {
        match self.cell(table, row, column)? {
            Cell::Number(x) => Some(*x),
            _ => None,
        }
    }

    fn text(&mut self, table: u32, row: u32, column: u32) -> Option<String> {
        match self.cell(table, row, column)? {
            Cell::Text(t) => Some(t.clone()),
            _ => None,
        }
    }

    fn length(&mut self, table: u32, row: u32, column: u32) -> Option<u32> {
        self.vector(table, row, column)
            .and_then(|v| u32::try_from(v.len()).ok())
    }

    fn element(&mut self, table: u32, row: u32, column: u32, index: u32) -> Option<f64> {
        self.vector(table, row, column)?
            .get(index as usize)
            .copied()
    }

    fn rank(&mut self, table: u32, row: u32, column: u32, x: f64) -> Option<u32> {
        let v = self.vector(table, row, column)?;
        u32::try_from(v.partition_point(|k| *k <= x)).ok()
    }

    fn get(&mut self, table: u32, row: u32) -> Vec<wit::types::Node> {
        let Some(t) = self.opened.get(table as usize) else {
            return to_nodes(&Value::Absent);
        };
        let fields = t.cells(row).iter().map(|(c, cell)| {
            let value = match cell {
                Cell::Number(x) => Value::Number(*x),
                Cell::Text(s) => Value::Text(s.clone()),
                Cell::Vector(v) => Value::Vector(v.clone()),
            };
            (t.column_name(*c).unwrap_or_default().to_owned(), value)
        });
        to_nodes(&Value::Record(fields.collect()))
    }
}

impl wit::source::Host for Host {
    fn read(
        &mut self,
        source: String,
        key: String,
    ) -> Result<Option<Vec<wit::types::Node>>, WitFailure> {
        if !self.grants.allows("source", &source) {
            return Err(not_granted("source", &source));
        }
        let records = self
            .sources
            .get(&source)
            .ok_or_else(|| failure("unknown-source", source.clone()))?;
        Ok(records.get(&key).map(to_nodes))
    }

    fn write(
        &mut self,
        source: String,
        key: String,
        data: Vec<wit::types::Node>,
    ) -> Result<(), WitFailure> {
        if !self.grants.allows("source", &source) {
            return Err(not_granted("source", &source));
        }
        let value = from_nodes(&data).map_err(|e| failure("invalid-value", e))?;
        let records = self
            .sources
            .get_mut(&source)
            .ok_or_else(|| failure("unknown-source", source.clone()))?;
        records.insert(key, value);
        Ok(())
    }
}

impl wit::secret::Host for Host {
    fn get(&mut self, name: String) -> Result<u32, WitFailure> {
        if !self.grants.allows("secret", &name) || !self.secrets.contains_key(&name) {
            return Err(not_granted("secret", &name));
        }
        self.handed.push(name);
        Ok(u32::try_from(self.handed.len() - 1).unwrap_or(u32::MAX))
    }
}

impl wit::http::Host for Host {
    fn send(&mut self, request: wit::http::Request) -> Result<wit::http::Response, WitFailure> {
        if !self.grants.allows("http", &request.url) {
            return Err(not_granted("http", &request.url));
        }
        let mut headers = BTreeMap::new();
        for header in request.headers {
            let value = match header.value {
                wit::http::HeaderValue::Plain(v) => v,
                wit::http::HeaderValue::Secret(handle) => self
                    .handed
                    .get(handle as usize)
                    .and_then(|name| self.secrets.get(name))
                    .cloned()
                    .ok_or_else(|| failure("invalid-secret", "unknown secret handle"))?,
            };
            headers.insert(header.name.to_ascii_lowercase(), value);
        }
        let call = HttpCall {
            method: request.method,
            url: request.url,
            headers,
        };
        let found = self.exchanges.iter().find(|e| {
            e.method == call.method
                && e.url == call.url
                && e.headers
                    .iter()
                    .all(|(k, v)| call.headers.get(k) == Some(v))
        });
        let answer = found.map(|e| wit::http::Response {
            status: e.status,
            headers: Vec::new(),
            body: e.body.as_bytes().to_vec(),
        });
        let message = format!("no canned response for {} {}", call.method, call.url);
        self.calls.push(call);
        answer.ok_or_else(|| failure("no-response", message))
    }
}

impl wit::math::Host for Host {
    fn ln(&mut self, x: f64) -> f64 {
        x.ln()
    }

    fn log1p(&mut self, x: f64) -> f64 {
        x.ln_1p()
    }

    fn exp(&mut self, x: f64) -> f64 {
        x.exp()
    }
}
