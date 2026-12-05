//! Checks of a manifest on its own and against its component bytes.

use std::collections::BTreeSet;
use std::fmt;

use sha2::{Digest, Sha256};

use crate::{BlockSpec, Manifest, PortSpec, WitVersion};

/// The capability interfaces a plugin may import.
pub const CAPABILITIES: [&str; 5] = ["tables", "source", "http", "secret", "math"];

/// Why a manifest or component was refused: a stable code and a message.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Problem {
    /// Kebab case, e.g. `sha256-mismatch`.
    pub code: String,
    /// For people.
    pub message: String,
}

impl Problem {
    /// A problem with `code` and `message`.
    pub fn new(code: &str, message: impl fmt::Display) -> Self {
        Self {
            code: code.to_owned(),
            message: message.to_string(),
        }
    }
}

impl fmt::Display for Problem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.code, self.message)
    }
}

impl std::error::Error for Problem {}

/// Lower-case hex SHA-256 of `bytes`.
#[must_use]
pub fn sha256_hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .fold(String::with_capacity(64), |mut hex, byte| {
            use fmt::Write as _;
            let _ = write!(hex, "{byte:02x}");
            hex
        })
}

impl Manifest {
    /// Checks names, versions, the WIT reference, the pin and the blocks.
    pub fn check(&self) -> Result<(), Problem> {
        kebab(&self.name, "plugin name")?;
        semver(&self.version, "plugin version")?;
        WitVersion::parse(&self.wit)?;
        if self.sha256.len() != 64
            || !self
                .sha256
                .bytes()
                .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
        {
            return Err(Problem::new(
                "invalid-manifest",
                "sha256 must be 64 lower-case hex digits",
            ));
        }
        if self.component.is_empty()
            || self.component.contains(['/', '\\'])
            || self.component.starts_with('.')
        {
            return Err(Problem::new(
                "invalid-manifest",
                "component must be a file name next to the manifest",
            ));
        }
        for capability in &self.capabilities {
            if !CAPABILITIES.contains(&capability.as_str()) {
                return Err(Problem::new(
                    "invalid-manifest",
                    format!("unknown capability '{capability}'"),
                ));
            }
        }
        unique(self.blocks.iter().map(|b| b.name.as_str()), "block")?;
        self.blocks.iter().try_for_each(check_block)
    }

    /// Checks that `bytes` are the pinned component.
    pub fn check_component(&self, bytes: &[u8]) -> Result<(), Problem> {
        let actual = sha256_hex(bytes);
        if actual == self.sha256 {
            return Ok(());
        }
        Err(Problem::new(
            "sha256-mismatch",
            format!(
                "{} is pinned to {}, the file has {actual}",
                self.component, self.sha256
            ),
        ))
    }
}

fn check_block(block: &BlockSpec) -> Result<(), Problem> {
    kebab(&block.name, "block name")?;
    semver(&block.version, "block version")?;
    let given = block.inputs.iter().chain(&block.params);
    unique(
        given.map(|p: &PortSpec| p.name.as_str()),
        "input or parameter",
    )?;
    unique(block.outputs.iter().map(|p| p.name.as_str()), "output")?;
    for (ports, what) in [
        (&block.inputs, "input"),
        (&block.outputs, "output"),
        (&block.params, "parameter"),
    ] {
        for port in ports {
            if port.name.is_empty() {
                return Err(Problem::new(
                    "invalid-manifest",
                    format!("block '{}': empty {what} name", block.name),
                ));
            }
        }
    }
    Ok(())
}

fn kebab(name: &str, what: &str) -> Result<(), Problem> {
    let ok = name.starts_with(|c: char| c.is_ascii_lowercase())
        && name
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
        && !name.ends_with('-')
        && !name.contains("--");
    if ok {
        return Ok(());
    }
    Err(Problem::new(
        "invalid-manifest",
        format!("{what} '{name}' must be kebab case"),
    ))
}

fn semver(version: &str, what: &str) -> Result<(), Problem> {
    let core = version.split(['-', '+']).next().unwrap_or_default();
    let parts: Vec<&str> = core.split('.').collect();
    if parts.len() == 3
        && parts
            .iter()
            .all(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()))
    {
        return Ok(());
    }
    Err(Problem::new(
        "invalid-manifest",
        format!("{what} '{version}' must be MAJOR.MINOR.PATCH"),
    ))
}

fn unique<'a>(names: impl Iterator<Item = &'a str>, what: &str) -> Result<(), Problem> {
    let mut seen = BTreeSet::new();
    for name in names {
        if !seen.insert(name) {
            return Err(Problem::new(
                "invalid-manifest",
                format!("{what} '{name}' twice"),
            ));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use crate::Manifest;

    const VALID: &str = "
name: rarity
version: 1.0.0
wit: decyra:plugin@1.0.0
component: rarity.wasm
sha256: 2cf24dba5fb0a30e26e83b2ac5b9e29e1b161e5c1fa7425e73043362938b9824
capabilities: [tables, math]
blocks:
  - name: lookup
    version: 1.0.0
    inputs: [{name: x, kind: number}]
    outputs: [{name: value, kind: number, optional: true}]
    params: [{name: table, kind: text}]
";

    #[test]
    fn a_valid_manifest_round_trips() {
        let manifest = Manifest::from_yaml(VALID).expect("valid");
        assert_eq!(manifest.reference(), "rarity@1.0.0");
        let again = Manifest::from_yaml(&manifest.to_yaml().expect("yaml")).expect("valid");
        assert_eq!(again, manifest);
        assert!(manifest.check_component(b"hello").is_ok());
        let wrong = manifest.check_component(b"other").expect_err("mismatch");
        assert_eq!(wrong.code, "sha256-mismatch");
    }

    #[test]
    fn bad_manifests_are_refused() {
        for (from, to) in [
            ("name: rarity", "name: Rarity"),
            ("version: 1.0.0\nwit", "version: 1.0\nwit"),
            ("wit: decyra:plugin@1.0.0", "wit: decyra:block@1.0.0"),
            ("component: rarity.wasm", "component: ../rarity.wasm"),
            ("[tables, math]", "[tables, files]"),
            ("sha256: 2c", "sha256: 2C"),
            ("capabilities", "unknown: 1\ncapabilities"),
            ("params: [{name: table", "params: [{name: x"),
        ] {
            let bad = VALID.replacen(from, to, 1);
            assert_ne!(bad, VALID, "{from}");
            assert!(Manifest::from_yaml(&bad).is_err(), "{to}");
        }
    }

    #[test]
    fn the_committed_schema_is_current() {
        let path = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../schema/plugin.schema.json"
        );
        let committed = std::fs::read_to_string(path).unwrap_or_default();
        let current = serde_json::to_string_pretty(&crate::schema()).expect("json") + "\n";
        if std::env::var_os("UPDATE_SCHEMA").is_some() {
            std::fs::write(path, &current).expect("write schema");
            return;
        }
        assert_eq!(
            committed, current,
            "run with UPDATE_SCHEMA=1 to refresh schema/plugin.schema.json"
        );
    }
}
