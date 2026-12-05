//! Host-side bindings of the WIT world `decyra:plugin/plugin`.

#![allow(missing_docs, clippy::all, clippy::pedantic)]

wasmtime::component::bindgen!({ path: "../../wit", world: "plugin" });

pub use decyra::plugin::types::{Failure as WitFailure, Field, Node, ValueKind};
pub use exports::decyra::plugin::block::Contract;
