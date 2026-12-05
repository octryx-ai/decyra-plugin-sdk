//! `decyra-plugin`: test a plugin component against fixtures, describe it,
//! or write its manifest.
//!
//! ```text
//! decyra-plugin test <component.wasm> <fixture.yaml>...
//! decyra-plugin describe <component.wasm>
//! decyra-plugin manifest <component.wasm> <name> <version>
//! ```

use std::path::Path;
use std::process::ExitCode;

use decyra_plugin_harness::{Fixture, Host, Limits, Plugin};
use decyra_plugin_manifest::Problem;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let outcome = match args
        .iter()
        .map(String::as_str)
        .collect::<Vec<_>>()
        .as_slice()
    {
        ["test", component, fixtures @ ..] if !fixtures.is_empty() => test(component, fixtures),
        ["describe", component] => describe(component),
        ["manifest", component, name, version] => manifest(component, name, version),
        _ => Err(Problem::new(
            "usage",
            "decyra-plugin test <component> <fixture>... | describe <component> | manifest <component> <name> <version>",
        )),
    };
    match outcome {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::FAILURE,
        Err(problem) => {
            eprintln!("{problem}");
            ExitCode::from(2)
        }
    }
}

fn read(component: &str) -> Result<Vec<u8>, Problem> {
    std::fs::read(component).map_err(|e| Problem::new("unreadable", format!("{component}: {e}")))
}

fn test(component: &str, fixtures: &[&str]) -> Result<bool, Problem> {
    let bytes = read(component)?;
    let mut passed = true;
    for path in fixtures {
        let fixture = Fixture::from_file(Path::new(path))?;
        let mut plugin = Plugin::new(&bytes, fixture.host()?, fixture.limits())?;
        let report = fixture.run(&mut plugin);
        println!("{path}\n{report}\n");
        passed &= report.passed();
    }
    Ok(passed)
}

fn describe(component: &str) -> Result<bool, Problem> {
    let plugin = Plugin::new(&read(component)?, Host::default(), Limits::default())?;
    let manifest = plugin.manifest("unnamed", "0.0.0", "component.wasm", &[])?;
    print!("{}", manifest.to_yaml()?);
    Ok(true)
}

fn manifest(component: &str, name: &str, version: &str) -> Result<bool, Problem> {
    let bytes = read(component)?;
    let plugin = Plugin::new(&bytes, Host::default(), Limits::default())?;
    let file = format!("{name}.wasm");
    print!(
        "{}",
        plugin.manifest(name, version, &file, &bytes)?.to_yaml()?
    );
    Ok(true)
}
