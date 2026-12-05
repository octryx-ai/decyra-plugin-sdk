//! The harness against the probe example plugin. Build it first:
//! `cargo build -p probe-plugin --target wasm32-wasip2 --release`.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use decyra_plugin_harness::{Fixture, Host, Limits, Plugin, Value};

fn probe() -> Vec<u8> {
    let target = std::env::var_os("CARGO_TARGET_DIR").map_or_else(
        || Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target"),
        PathBuf::from,
    );
    let path = target.join("wasm32-wasip2/release/probe_plugin.wasm");
    std::fs::read(&path).unwrap_or_else(|e| {
        panic!(
            "{}: {e}; build it with cargo build -p probe-plugin --target wasm32-wasip2 --release",
            path.display()
        )
    })
}

fn fixture() -> Fixture {
    Fixture::from_file(&Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/probe.yaml"))
        .expect("fixture")
}

#[test]
fn the_probe_fixture_passes() {
    let fixture = fixture();
    let mut plugin =
        Plugin::new(&probe(), fixture.host().expect("host"), fixture.limits()).expect("plugin");
    let report = fixture.run(&mut plugin);
    assert!(report.passed(), "{report}");
    let host = plugin.host().expect("host");
    assert_eq!(
        host.calls.len(),
        1,
        "only the granted request reached the fake network"
    );
    assert_eq!(
        host.calls[0].headers["authorization"], "Bearer abc",
        "the host filled in the secret"
    );
}

#[test]
fn the_component_describes_its_blocks_and_capabilities() {
    let bytes = probe();
    let plugin = Plugin::new(&bytes, Host::default(), Limits::default()).expect("plugin");
    let names: Vec<_> = plugin.blocks().iter().map(|b| b.name.as_str()).collect();
    assert_eq!(names, ["echo", "lookup", "math", "store", "fetch"]);
    assert_eq!(
        plugin.capabilities(),
        ["http", "math", "secret", "source", "tables"]
    );
    let manifest = plugin
        .manifest("probe", "1.0.0", "probe.wasm", &bytes)
        .expect("manifest");
    assert!(manifest.check_component(&bytes).is_ok());
    assert_eq!(manifest.wit, "decyra:plugin@1.0.0");
}

#[test]
fn fuel_and_memory_are_bounded_and_the_instance_recovers() {
    let fixture = fixture();
    let limits = Limits {
        memory_mb: 64,
        fuel: 1,
    };
    let mut plugin =
        Plugin::new(&probe(), fixture.host().expect("host"), Limits::default()).expect("plugin");
    let echo = |p: &mut Plugin| {
        p.run(
            "echo",
            &BTreeMap::from([("value".into(), Value::Number(1.0))]),
            &BTreeMap::new(),
        )
    };
    assert!(echo(&mut plugin).is_ok());
    let mut starved =
        Plugin::new(&probe(), fixture.host().expect("host"), Limits::default()).expect("plugin");
    starved.set_limits(limits);
    let failure = echo(&mut starved).expect_err("out of fuel");
    assert_eq!(failure.code, "trap");
    starved.set_limits(Limits::default());
    assert!(
        echo(&mut starved).is_ok(),
        "a fresh instance after the trap"
    );
    let tiny = Limits {
        memory_mb: 1,
        fuel: 1_000_000,
    };
    assert!(
        Plugin::new(&probe(), Host::default(), tiny).is_err(),
        "the instance needs more than 1 MB"
    );
}

#[test]
fn a_core_module_is_not_a_plugin() {
    let failure = Plugin::new(b"\0asm\x01\0\0\0", Host::default(), Limits::default())
        .err()
        .expect("refused");
    assert_eq!(failure.code, "not-a-component");
}
