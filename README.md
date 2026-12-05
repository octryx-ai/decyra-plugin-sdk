# Decyra Plugin SDK

Build blocks for [Decyra](https://github.com/octryx-ai) pipelines as
WebAssembly components, test them locally, and ship them without a new
platform release.

A **plugin** is a WebAssembly component plus a manifest (`plugin.yaml`). It
exports one or more **blocks**: typed functions with declared inputs,
outputs and parameters. The platform loads plugins at runtime from a plugin
folder or from its artifact store (pinned by SHA-256), checks their contract
and WIT version, and runs them in a sandbox with memory, fuel and time
limits. A plugin can only reach the outside world through **capabilities**
the pipeline configuration grants it: shared tables, data sources, HTTP to
allowed targets, and secrets by handle.

| Part | Path | What it is |
|---|---|---|
| WIT contract | [`wit/`](wit) | `decyra:plugin@1.0.0`, the single source of truth |
| Guest SDK | [`crates/decyra-plugin`](crates/decyra-plugin) | Rust traits and a macro to write blocks |
| Manifest | [`crates/decyra-plugin-manifest`](crates/decyra-plugin-manifest), [`schema/plugin.schema.json`](schema/plugin.schema.json) | `plugin.yaml` model, JSON Schema, checks |
| Test harness | [`crates/decyra-plugin-harness`](crates/decyra-plugin-harness) | fake host and CLI `decyra-plugin` |
| Example | [`examples/probe`](examples/probe) | one block per capability |
| Guide | [`docs/writing-a-plugin.md`](docs/writing-a-plugin.md) | step by step |

## The contract in short

`wit/` defines one package, `decyra:plugin@1.0.0`:

- **`types`**: values are `number` (f64), `text`, `boolean`, `list`,
  `vector` (f64 block) and `record`, plus `absent`. The component model has
  no recursive types, so a value travels as a flat tree of nodes where lists
  and records point to later nodes by index. Failures carry a stable `code`
  and a `message`.
- **`block`** (exported): `describe()` returns the contracts of the plugin's
  blocks (name, version, typed inputs, outputs, parameters);
  `run(block, inputs, params)` runs one, with arguments in contract order.
- **Capabilities** (imported, each its own interface):
  - `tables`: read host-held shared tables in place. Rows and columns resolve
    to indices once; cells are read by index; `rank` binary-searches an
    ascending vector cell in the host. Nothing is copied per instance.
  - `source`: read and write records of a data source the platform
    configures.
  - `http`: send requests to targets the configuration allows.
  - `secret`: get a handle to a secret; the host fills it into an HTTP header,
    the plugin never sees the value.
  - `math`: `ln`, `log1p` and `exp` from the host's libm, so results are bit
    for bit what native code computes on the same machine.

A component imports only the interfaces it calls. The platform grants them
per plugin and per pipeline (`table:<name>`, `source:<name>`,
`http:<url prefix>`, `secret:<name>`); `math` is always granted. A call to a
capability that is not granted fails with `not-granted`.

## A block in Rust

```rust
use decyra_plugin::{Args, Block, Contract, Failure, Kind, Outputs};
use decyra_plugin::host::math;

pub struct Surprise;

impl Block for Surprise {
    fn contract() -> Contract {
        Contract::new("surprise", "1.0.0", "-ln p of a probability.")
            .input("p", Kind::Number, "a probability in (0, 1]")
            .output("surprise", Kind::Number, "-ln p")
    }

    fn run(args: &Args) -> Result<Outputs, Failure> {
        Ok(Outputs::new().set("surprise", -math::ln(args.number("p")?)))
    }
}

decyra_plugin::plugin!(Surprise);
```

Build it with `cargo build --release --target wasm32-wasip2` (crate type
`cdylib`). The SDK checks required inputs and kinds before `run` and the
declared outputs after it.

## Test it

```sh
cargo run -p decyra-plugin-harness -- test my_plugin.wasm tests/cases.yaml
cargo run -p decyra-plugin-harness -- manifest my_plugin.wasm my-plugin 1.0.0 > plugin.yaml
```

A fixture declares what the fake host holds (tables, sources, secrets, HTTP
exchanges), which capabilities are granted, and cases with expected outputs.
Numbers compare bit for bit unless a case sets a `tolerance`. See
[`crates/decyra-plugin-harness/tests/fixtures/probe.yaml`](crates/decyra-plugin-harness/tests/fixtures/probe.yaml).

## The manifest

```yaml
name: rarity
version: 1.0.0
wit: decyra:plugin@1.0.0
component: rarity.wasm
sha256: 4c1b…            # of the component file
license: Apache-2.0
capabilities: [math, tables]
blocks:
  - name: lookup
    version: 1.0.0
    inputs: [{name: x, kind: number}]
    outputs: [{name: value, kind: number}]
    params: [{name: table, kind: text}, {name: column, kind: text}]
```

The harness writes it from the component (`manifest`), so contract,
capabilities and pin always match the bytes. The platform checks all three
again at load.

## Versions

- The WIT package follows semantic versioning. Minor versions only add;
  a new major is a new world. A platform runs plugins of its own major and
  of older minors.
- Plugins and blocks have their own versions. Pipelines refer to
  `name@version`.

## Develop

```sh
rustup target add wasm32-wasip2
scripts/check.sh   # fmt, clippy (host and wasm32-wasip2), probe build, tests
```

## License

Apache-2.0, see [LICENSE](LICENSE).
