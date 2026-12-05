//! The glue behind [`crate::plugin!`]: wire values in, checks, wire values out.

use crate::bindings::decyra::plugin::types::Node;
use crate::bindings::exports::decyra::plugin::block as wire;
use crate::contract::{fits, kind_name};
use crate::{Args, Contract, Failure, Outputs, Port, Value};

/// A value on the wire.
pub type Tree = Vec<Node>;

/// A block's run function.
pub type Run = fn(&Args) -> Result<Outputs, Failure>;

/// The contracts as the WIT describes them.
#[must_use]
pub fn describe(contracts: &[Contract]) -> Vec<wire::Contract> {
    contracts.iter().map(Contract::to_wire).collect()
}

/// Runs block number `block`: decodes and checks its arguments, runs it,
/// encodes its outputs in contract order.
pub fn run(
    contracts: &[Contract],
    runs: &[Run],
    block: u32,
    inputs: &[Tree],
    params: &[Tree],
) -> Result<Vec<Tree>, Failure> {
    let at = block as usize;
    let (Some(contract), Some(run)) = (contracts.get(at), runs.get(at)) else {
        return Err(Failure::new(
            "unknown-block",
            format!("no block number {block}"),
        ));
    };
    let args = Args {
        contract,
        inputs: decode(&contract.inputs, inputs, "input")?,
        params: decode(&contract.params, params, "parameter")?,
    };
    encode(contract, run(&args)?)
}

fn decode(ports: &[Port], trees: &[Tree], what: &str) -> Result<Vec<Value>, Failure> {
    let mut values = Vec::with_capacity(ports.len());
    for (at, port) in ports.iter().enumerate() {
        let value = match trees.get(at) {
            Some(tree) => Value::from_nodes(tree).map_err(Failure::invalid_input)?,
            None => Value::Absent,
        };
        check(port, &value, what)?;
        values.push(value);
    }
    Ok(values)
}

fn check(port: &Port, value: &Value, what: &str) -> Result<(), Failure> {
    if value.is_absent() {
        if port.optional {
            return Ok(());
        }
        return Err(Failure::invalid_input(format!(
            "{what} '{}' is missing",
            port.name
        )));
    }
    if fits(port.kind, value) {
        return Ok(());
    }
    Err(Failure::invalid_input(format!(
        "{what} '{}' must be {}",
        port.name,
        kind_name(port.kind)
    )))
}

fn encode(contract: &Contract, outputs: Outputs) -> Result<Vec<Tree>, Failure> {
    let mut values = vec![Value::Absent; contract.outputs.len()];
    for (name, value) in outputs.values {
        let Some(at) = contract.outputs.iter().position(|port| port.name == name) else {
            return Err(Failure::new(
                "internal",
                format!("undeclared output '{name}'"),
            ));
        };
        values[at] = value;
    }
    for (port, value) in contract.outputs.iter().zip(&values) {
        check(port, value, "output").map_err(|f| Failure::new("internal", f.message))?;
    }
    Ok(values.iter().map(Value::to_nodes).collect())
}
