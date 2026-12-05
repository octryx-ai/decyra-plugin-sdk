//! Runs a Decyra plugin component locally against a fake host.
//!
//! The fake host holds the tables, sources, secrets and HTTP responses a
//! fixture declares, grants capabilities like the platform does
//! (`table:<name>`, `source:<name>`, `secret:<name>`, `http:<url prefix>`),
//! and enforces memory and fuel limits. [`Plugin`] runs single calls;
//! [`Fixture`] runs a YAML file of cases and compares outputs bit for bit.
//!
//! ```no_run
//! use decyra_plugin_harness::{Fixture, Plugin};
//!
//! let fixture = Fixture::from_file("tests/lookup.yaml".as_ref()).unwrap();
//! let mut plugin = Plugin::from_file("probe_plugin.wasm".as_ref(), fixture.host().unwrap()).unwrap();
//! let report = fixture.run(&mut plugin);
//! assert!(report.passed(), "{report}");
//! ```

#![forbid(unsafe_code)]

mod bindings;
mod convert;
mod describe;
mod fixture;
mod host;
mod plugin;
mod table;

pub use convert::{from_json, same, to_json};
pub use decyra_plugin::{Failure, Value};
pub use fixture::{Case, Fixture, LimitSpec, Report};
pub use host::{Exchange, Grants, Host, HttpCall};
pub use plugin::{Limits, Plugin};
pub use table::{Cell, Table};
