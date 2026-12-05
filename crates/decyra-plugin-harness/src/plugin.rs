//! A plugin component in the harness: compiled once, one instance reused
//! across calls (as the platform reuses it per worker), re-created after a
//! trap. Memory and fuel are bounded per call.

use std::collections::BTreeMap;
use std::path::Path;

use decyra_plugin::{Failure, Value};
use decyra_plugin_manifest::{
    BlockSpec, CAPABILITIES, Manifest, PortSpec, Problem, WitVersion, sha256_hex,
};
use wasmtime::component::{Component, HasSelf, Linker};
use wasmtime::{Engine, ResourceLimiter, Store};

use crate::bindings::{Plugin as Bindings, PluginPre};
use crate::convert::{from_nodes, to_nodes};
use crate::describe::{block_spec, check_wit, interface};
use crate::host::Host;

/// Bounds of one call.
#[derive(Debug, Clone, Copy)]
pub struct Limits {
    /// All linear memory of the instance, in MB.
    pub memory_mb: u32,
    /// Instructions of one call (wasmtime fuel).
    pub fuel: u64,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            memory_mb: 64,
            fuel: 1_000_000_000,
        }
    }
}

struct State {
    host: Host,
    memory: usize,
}

impl ResourceLimiter for State {
    fn memory_growing(
        &mut self,
        _current: usize,
        desired: usize,
        _max: Option<usize>,
    ) -> wasmtime::Result<bool> {
        Ok(desired <= self.memory)
    }

    fn table_growing(
        &mut self,
        _current: usize,
        desired: usize,
        _max: Option<usize>,
    ) -> wasmtime::Result<bool> {
        Ok(desired <= 100_000)
    }
}

/// A loaded plugin.
pub struct Plugin {
    component: Component,
    pre: PluginPre<State>,
    limits: Limits,
    blocks: Vec<BlockSpec>,
    live: Option<(Store<State>, Bindings)>,
    idle: Option<Host>,
}

impl Plugin {
    /// Loads the component at `path` with `host`.
    pub fn from_file(path: &Path, host: Host) -> Result<Self, Problem> {
        let bytes = std::fs::read(path)
            .map_err(|e| Problem::new("unreadable", format!("{}: {e}", path.display())))?;
        Self::new(&bytes, host, Limits::default())
    }

    /// Compiles and links `bytes`, then asks the component for its blocks.
    pub fn new(bytes: &[u8], host: Host, limits: Limits) -> Result<Self, Problem> {
        let mut config = wasmtime::Config::new();
        config.consume_fuel(true);
        let engine = Engine::new(&config).map_err(|e| Problem::new("internal", e))?;
        let component =
            Component::new(&engine, bytes).map_err(|e| Problem::new("not-a-component", e))?;
        check_wit(&component, &engine)?;
        let mut linker = Linker::new(&engine);
        Bindings::add_to_linker::<State, HasSelf<Host>>(&mut linker, |s| &mut s.host)
            .map_err(|e| Problem::new("internal", e))?;
        linker
            .define_unknown_imports_as_traps(&component)
            .map_err(|e| Problem::new("internal", e))?;
        let pre = linker
            .instantiate_pre(&component)
            .and_then(PluginPre::new)
            .map_err(|e| Problem::new("not-a-plugin", format!("{e:#}")))?;
        let mut plugin = Self {
            component,
            pre,
            limits,
            blocks: Vec::new(),
            live: None,
            idle: Some(host),
        };
        let (store, bindings) = plugin.instance()?;
        let contracts = bindings
            .decyra_plugin_block()
            .call_describe(&mut *store)
            .map_err(|e| Problem::new("trap", e))?;
        plugin.blocks = contracts.iter().map(block_spec).collect();
        Ok(plugin)
    }

    /// The blocks the component describes.
    #[must_use]
    pub fn blocks(&self) -> &[BlockSpec] {
        &self.blocks
    }

    /// The capability interfaces the component imports (`tables`, `math` …).
    #[must_use]
    pub fn capabilities(&self) -> Vec<String> {
        let engine = self.pre.engine();
        let mut names: Vec<String> = self
            .component
            .component_type()
            .imports(engine)
            .filter_map(|(name, _)| interface(name, "decyra:plugin/"))
            .filter(|name| CAPABILITIES.contains(&name.as_str()))
            .collect();
        names.sort();
        names
    }

    /// The host as the plugin left it (sources written, HTTP calls made).
    #[must_use]
    pub fn host(&self) -> Option<&Host> {
        self.live
            .as_ref()
            .map(|(store, _)| &store.data().host)
            .or(self.idle.as_ref())
    }

    /// A manifest for `bytes` (this component) under `name@version`.
    pub fn manifest(
        &self,
        name: &str,
        version: &str,
        component: &str,
        bytes: &[u8],
    ) -> Result<Manifest, Problem> {
        let manifest = Manifest {
            name: name.to_owned(),
            version: version.to_owned(),
            wit: WitVersion::CURRENT.to_string(),
            component: component.to_owned(),
            sha256: sha256_hex(bytes),
            license: Some("Apache-2.0".into()),
            capabilities: self.capabilities(),
            blocks: self.blocks.clone(),
        };
        manifest.check()?;
        Ok(manifest)
    }

    /// Runs block `block` on named inputs and parameters; outputs by name.
    pub fn run(
        &mut self,
        block: &str,
        inputs: &BTreeMap<String, Value>,
        params: &BTreeMap<String, Value>,
    ) -> Result<BTreeMap<String, Value>, Failure> {
        let at = self
            .blocks
            .iter()
            .position(|b| b.name == block)
            .ok_or_else(|| Failure::new("unknown-block", block))?;
        let spec = self.blocks[at].clone();
        let inputs = positional(&spec.inputs, inputs, "input")?;
        let params = positional(&spec.params, params, "parameter")?;
        let fuel = self.limits.fuel;
        let (store, bindings) = self
            .instance()
            .map_err(|p| Failure::new(&p.code, p.message))?;
        store
            .set_fuel(fuel)
            .map_err(|e| Failure::new("internal", e.to_string()))?;
        let answer = bindings.decyra_plugin_block().call_run(
            &mut *store,
            u32::try_from(at).unwrap_or(u32::MAX),
            &inputs,
            &params,
        );
        match answer {
            Ok(Ok(outputs)) => named(&spec.outputs, &outputs),
            Ok(Err(f)) => Err(Failure::new(&f.code, f.message)),
            Err(trap) => {
                self.discard();
                Err(Failure::new("trap", format!("{trap:#}")))
            }
        }
    }

    fn instance(&mut self) -> Result<(&mut Store<State>, &Bindings), Problem> {
        if self.live.is_none() {
            let host = self.idle.take().unwrap_or_default();
            let memory =
                usize::try_from(u64::from(self.limits.memory_mb) << 20).unwrap_or(usize::MAX);
            let mut store = Store::new(self.pre.engine(), State { host, memory });
            store.limiter(|s| s);
            store
                .set_fuel(self.limits.fuel)
                .map_err(|e| Problem::new("internal", e))?;
            let bindings = self
                .pre
                .instantiate(&mut store)
                .map_err(|e| Problem::new("trap", format!("{e:#}")))?;
            self.live = Some((store, bindings));
        }
        let (store, bindings) = self
            .live
            .as_mut()
            .ok_or_else(|| Problem::new("internal", "no instance"))?;
        Ok((store, bindings))
    }

    fn discard(&mut self) {
        if let Some((store, _)) = self.live.take() {
            self.idle = Some(store.into_data().host);
        }
    }
}

fn positional(
    ports: &[PortSpec],
    given: &BTreeMap<String, Value>,
    what: &str,
) -> Result<Vec<Vec<crate::bindings::Node>>, Failure> {
    if let Some(unknown) = given.keys().find(|k| !ports.iter().any(|p| &p.name == *k)) {
        return Err(Failure::invalid_input(format!(
            "undeclared {what} '{unknown}'"
        )));
    }
    Ok(ports
        .iter()
        .map(|p| to_nodes(given.get(&p.name).unwrap_or(&Value::Absent)))
        .collect())
}

fn named(
    ports: &[PortSpec],
    outputs: &[Vec<crate::bindings::Node>],
) -> Result<BTreeMap<String, Value>, Failure> {
    ports
        .iter()
        .zip(outputs)
        .map(|(p, nodes)| {
            Ok((
                p.name.clone(),
                from_nodes(nodes).map_err(|e| Failure::new("invalid-output", e))?,
            ))
        })
        .collect()
}

impl Plugin {
    /// Changes the bounds of later calls.
    pub fn set_limits(&mut self, limits: Limits) {
        self.limits = limits;
    }
}
