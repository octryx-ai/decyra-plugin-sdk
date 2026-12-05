//! The WIT version a plugin implements and whether a host supports it.

use crate::Problem;

/// The WIT package of Decyra plugins.
pub const PACKAGE: &str = "decyra:plugin";

/// `decyra:plugin@MAJOR.MINOR.PATCH`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct WitVersion {
    /// Breaking changes.
    pub major: u32,
    /// Additions.
    pub minor: u32,
    /// Fixes of documentation only.
    pub patch: u32,
}

impl WitVersion {
    /// The version of this SDK's WIT.
    pub const CURRENT: Self = Self {
        major: 1,
        minor: 0,
        patch: 0,
    };

    /// Parses `decyra:plugin@1.2.3`.
    pub fn parse(text: &str) -> Result<Self, Problem> {
        let bad = || {
            Problem::new(
                "invalid-wit",
                format!("'{text}' is not {PACKAGE}@MAJOR.MINOR.PATCH"),
            )
        };
        let version = text
            .strip_prefix(PACKAGE)
            .and_then(|rest| rest.strip_prefix('@'))
            .ok_or_else(bad)?;
        let parts = version
            .split('.')
            .map(str::parse)
            .collect::<Result<Vec<u32>, _>>()
            .map_err(|_| bad())?;
        let [major, minor, patch] = parts[..] else {
            return Err(bad());
        };
        Ok(Self {
            major,
            minor,
            patch,
        })
    }

    /// True when a host implementing `self` can run a plugin built for
    /// `plugin`: same major, and no newer minor than the host knows.
    #[must_use]
    pub fn runs(self, plugin: Self) -> bool {
        self.major == plugin.major && plugin.minor <= self.minor
    }
}

impl std::fmt::Display for WitVersion {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{PACKAGE}@{}.{}.{}", self.major, self.minor, self.patch)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_and_compares_versions() {
        let v = WitVersion::parse("decyra:plugin@1.2.3").expect("valid");
        assert_eq!((v.major, v.minor, v.patch), (1, 2, 3));
        assert_eq!(v.to_string(), "decyra:plugin@1.2.3");
        let host = WitVersion::parse("decyra:plugin@1.1.0").expect("valid");
        assert!(host.runs(WitVersion::parse("decyra:plugin@1.0.0").expect("valid")));
        assert!(!host.runs(v), "newer minor");
        assert!(!host.runs(WitVersion::parse("decyra:plugin@2.0.0").expect("valid")));
        for bad in [
            "decyra:plugin@1.0",
            "decyra:block@1.0.0",
            "decyra:plugin@x.0.0",
            "1.0.0",
        ] {
            assert!(WitVersion::parse(bad).is_err(), "{bad}");
        }
    }
}
