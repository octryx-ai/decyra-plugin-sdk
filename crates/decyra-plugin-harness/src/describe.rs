//! What a component says about itself: its WIT version, its imports and
//! the contracts of its blocks.

use decyra_plugin_manifest::{BlockSpec, Kind, PortSpec, Problem, WitVersion};
use wasmtime::Engine;
use wasmtime::component::Component;

use crate::bindings::exports::decyra::plugin::block::Port;
use crate::bindings::{Contract, ValueKind};

/// Refuses components whose `block` export is of a WIT version this
/// harness cannot run.
pub(crate) fn check_wit(component: &Component, engine: &Engine) -> Result<(), Problem> {
    let exports: Vec<String> = component
        .component_type()
        .exports(engine)
        .map(|(n, _)| n.to_owned())
        .collect();
    let block = exports
        .iter()
        .find_map(|n| n.strip_prefix("decyra:plugin/block@"))
        .ok_or_else(|| {
            Problem::new(
                "not-a-plugin",
                format!("exports {exports:?}, not decyra:plugin/block"),
            )
        })?;
    let version = WitVersion::parse(&format!("decyra:plugin@{block}"))?;
    if WitVersion::CURRENT.runs(version) {
        return Ok(());
    }
    Err(Problem::new(
        "unsupported-wit",
        format!("{version}; this harness runs {}", WitVersion::CURRENT),
    ))
}

pub(crate) fn interface(name: &str, package: &str) -> Option<String> {
    let rest = name.strip_prefix(package)?;
    Some(rest.split('@').next().unwrap_or(rest).to_owned())
}

pub(crate) fn block_spec(contract: &Contract) -> BlockSpec {
    let ports = |ports: &[Port]| {
        ports
            .iter()
            .map(|p| PortSpec {
                name: p.name.clone(),
                kind: kind(p.kind),
                optional: p.optional,
                doc: p.doc.clone(),
            })
            .collect()
    };
    BlockSpec {
        name: contract.name.clone(),
        version: contract.version.clone(),
        doc: contract.doc.clone(),
        inputs: ports(&contract.inputs),
        outputs: ports(&contract.outputs),
        params: ports(&contract.params),
    }
}

fn kind(kind: ValueKind) -> Kind {
    match kind {
        ValueKind::Number => Kind::Number,
        ValueKind::Text => Kind::Text,
        ValueKind::Boolean => Kind::Boolean,
        ValueKind::List => Kind::List,
        ValueKind::Vector => Kind::Vector,
        ValueKind::Record => Kind::Record,
        ValueKind::Any => Kind::Any,
    }
}
