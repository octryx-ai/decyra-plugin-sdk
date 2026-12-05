//! Capabilities the host offers. Each is a WIT interface; a component
//! imports only those it calls, and the host links only those the pipeline
//! configuration grants the plugin. Outside a host (native unit tests) the
//! calls are not available.

use crate::bindings::decyra::plugin as wit;
use crate::{Failure, Value};

/// Shared tables the host holds once; read in place, never copied in whole.
pub mod tables {
    use super::{Failure, Value, wit};

    /// A table opened by its binding name (capability `table:<name>`).
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub struct Table(u32);

    /// A row of a table, found by key.
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub struct Row(u32);

    /// A column of a table, found by name.
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub struct Column(u32);

    impl Table {
        /// Opens table `name`; `not-granted` unless the configuration allows it.
        pub fn open(name: &str) -> Result<Self, Failure> {
            wit::tables::open(name).map(Self)
        }

        /// The column `name`, if the table has it.
        #[must_use]
        pub fn column(self, name: &str) -> Option<Column> {
            wit::tables::column(self.0, name).map(Column)
        }

        /// The row with `key`, if there is one.
        #[must_use]
        pub fn row(self, key: &str) -> Option<Row> {
            wit::tables::row(self.0, key).map(Row)
        }

        /// A number cell.
        #[must_use]
        pub fn number(self, row: Row, column: Column) -> Option<f64> {
            wit::tables::number(self.0, row.0, column.0)
        }

        /// A text cell.
        #[must_use]
        pub fn text(self, row: Row, column: Column) -> Option<String> {
            wit::tables::text(self.0, row.0, column.0)
        }

        /// The length of a vector cell.
        #[must_use]
        pub fn length(self, row: Row, column: Column) -> Option<u32> {
            wit::tables::length(self.0, row.0, column.0)
        }

        /// Element `index` of a vector cell.
        #[must_use]
        pub fn element(self, row: Row, column: Column, index: u32) -> Option<f64> {
            wit::tables::element(self.0, row.0, column.0, index)
        }

        /// How many elements of an ascending vector cell are `<= x`.
        #[must_use]
        pub fn rank(self, row: Row, column: Column, x: f64) -> Option<u32> {
            wit::tables::rank(self.0, row.0, column.0, x)
        }

        /// The whole row as a record (a copy).
        #[must_use]
        pub fn get(self, row: Row) -> Value {
            Value::from_nodes(&wit::tables::get(self.0, row.0)).unwrap_or_default()
        }
    }
}

/// Mathematics from the host's libm: bit for bit what native code computes.
pub mod math {
    use super::wit;

    /// Natural logarithm.
    #[must_use]
    pub fn ln(x: f64) -> f64 {
        wit::math::ln(x)
    }

    /// `ln(1 + x)`, exact for small `x`.
    #[must_use]
    pub fn log1p(x: f64) -> f64 {
        wit::math::log1p(x)
    }

    /// `e^x`.
    #[must_use]
    pub fn exp(x: f64) -> f64 {
        wit::math::exp(x)
    }
}

/// Configured data sources (capability `source:<name>`).
pub mod source {
    use super::{Failure, Value, wit};

    /// The record at `key` in `source`, or `None`.
    pub fn read(source: &str, key: &str) -> Result<Option<Value>, Failure> {
        let found = wit::source::read(source, key)?;
        found
            .map(|nodes| Value::from_nodes(&nodes).map_err(|e| Failure::new("internal", e)))
            .transpose()
    }

    /// Replaces the record at `key` in `source`.
    pub fn write(source: &str, key: &str, record: &Value) -> Result<(), Failure> {
        wit::source::write(source, key, &record.to_nodes())
    }
}

/// Secrets as handles (capability `secret:<name>`).
pub mod secret {
    use super::{Failure, wit};

    /// A secret the plugin can pass on but not read.
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub struct Secret(pub(crate) u32);

    /// The secret `name`.
    pub fn get(name: &str) -> Result<Secret, Failure> {
        wit::secret::get(name).map(Secret)
    }
}

/// HTTP to allowed targets (capability `http:<url prefix>`).
pub mod http {
    use super::{Failure, wit};
    use crate::host::secret::Secret;

    pub use wit::http::{Header, HeaderValue, Request, Response};

    /// A plain header.
    #[must_use]
    pub fn header(name: &str, value: &str) -> Header {
        Header {
            name: name.to_owned(),
            value: HeaderValue::Plain(value.to_owned()),
        }
    }

    /// A header whose value the host fills in from a secret.
    #[must_use]
    pub fn secret_header(name: &str, secret: Secret) -> Header {
        Header {
            name: name.to_owned(),
            value: HeaderValue::Secret(secret.0),
        }
    }

    /// Sends `request`; `not-granted` for a target the configuration does not allow.
    pub fn send(request: &Request) -> Result<Response, Failure> {
        wit::http::send(request)
    }
}
