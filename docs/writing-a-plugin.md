# Writing a plugin

This guide takes a block from an empty crate to a tested component with a
manifest.

## 1. The crate

```toml
[package]
name = "my-plugin"
version = "1.0.0"
edition = "2024"

[lib]
crate-type = ["cdylib", "rlib"]   # rlib: native unit tests of the logic

[dependencies]
decyra-plugin = { git = "https://github.com/octryx-ai/decyra-plugin-sdk", tag = "v1.0.0" }

[profile.release]
opt-level = 3
lto = true
codegen-units = 1
strip = true
```

Add the target once: `rustup target add wasm32-wasip2`.

## 2. Blocks

A block implements [`Block`](../crates/decyra-plugin/src/lib.rs): a
`contract()` and a `run(&Args)`. List all blocks of the crate once:

```rust
decyra_plugin::plugin!(Lookup, TailSurprise);
```

The order is the block number on the wire; append new blocks at the end.

**Contract.** Name and version in kebab case and semver; ports with a
[`Kind`]: `Number`, `Text`, `Boolean`, `List`, `Vector`, `Record`, `Any`.

```rust
Contract::new("lookup", "1.0.0", "A number from a keyed table.")
    .input("x", Kind::Number, "the key as a number")
    .param("table", Kind::Text, "table binding")
    .optional_param("fallback", Kind::Number, "when the key is missing")
    .output("value", Kind::Number, "the number or the fallback")
```

Inputs come from the pipeline per event; parameters are written in the
step. Names are unique across inputs and parameters.

**Run.** Read arguments by name (`args.number("x")?`, `args.text_or("k",
"?")?`, `args.vector("v")?`, `args.texts("chain")?`); answer with
`Outputs::new().set("value", v)`. An `Option` sets the output absent when
`None`. Fail with `Failure::invalid_input("…")` or `Failure::new("code",
"…")`; the step fails with that code.

The SDK has already checked that required inputs are present and of their
kind, and checks after `run` that every required output is set.

## 3. Capabilities

All in [`decyra_plugin::host`](../crates/decyra-plugin/src/host.rs):

| Module | Calls | Granted by |
|---|---|---|
| `tables` | `Table::open(name)`, `row(key)`, `column(name)`, `number`, `text`, `length`, `element`, `rank`, `get` | `table:<name>` |
| `source` | `read(source, key)`, `write(source, key, record)` | `source:<name>` |
| `http` | `send(&Request)`, `header`, `secret_header` | `http:<url prefix>` |
| `secret` | `get(name)` → handle | `secret:<name>` |
| `math` | `ln`, `log1p`, `exp` | always |

**Tables** are held once by the host and shared by every instance. Resolve
the row and column once per call and read cells by index; for ascending
vector cells (knots, thresholds) `rank(row, column, x)` counts the elements
`<= x` with a binary search in the host. `get(row)` copies a whole row; use
it only for small rows.

**Mathematics.** Rust's `f64::ln` in a wasm guest comes from a different
libm than the platform's native code; results can differ in the last bit.
Use `host::math` wherever a result must equal a native reference.

**No other world.** The component may link WASI imports (Rust's `std` does),
but the platform traps every call to them: no files, environment, clock,
randomness or stdout. Use `BTreeMap` rather than `HashMap` (its seed needs
randomness), and keep state only as a cache: instances are reused per
worker, but may be replaced at any time.

## 4. Test natively, then as a component

Keep the logic in plain functions that take the host calls as arguments
(for example `ln: fn(f64) -> f64`, a trait for table reads) and unit-test
them natively with `cargo test`. Then test the built component with the
harness:

```yaml
# tests/lookup.yaml
tables:
  rates:
    "12": {p: 0.5}
    "?": {p: 0.25}
cases:
  - name: integer part of the key
    block: lookup
    inputs: {x: 12.9}
    params: {table: rates, column: p, fallback: 0.1}
    expect: {value: 0.5}
  - name: table not granted
    block: lookup
    inputs: {x: 1}
    params: {table: other, column: p}
    failure: not-granted
```

```sh
cargo build --release --target wasm32-wasip2
decyra-plugin test target/wasm32-wasip2/release/my_plugin.wasm tests/*.yaml
```

Without `grants:`, a fixture grants everything it declares. Numbers may be
written `"NaN"`, `"inf"`, `"-inf"`; they compare bit for bit (any NaN
equals any NaN) unless the case sets `tolerance`. `limits: {memoryMb, fuel}`
bounds each call. From Rust, use `decyra_plugin_harness::{Fixture, Plugin}`
in an integration test.

## 5. Manifest and delivery

```sh
decyra-plugin manifest target/wasm32-wasip2/release/my_plugin.wasm my-plugin 1.0.0 > plugin.yaml
cp target/wasm32-wasip2/release/my_plugin.wasm my-plugin.wasm
```

The manifest carries the contracts the component describes, the capability
interfaces it imports and the SHA-256 of its bytes. The platform loads
`plugin.yaml` plus the component from its plugin folder, or by SHA-256 from
its artifact store once the plugin is approved, and refuses it when the
hash, the WIT version, the contracts or the capabilities do not match.
