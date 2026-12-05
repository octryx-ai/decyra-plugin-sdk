//! Guest SDK for Decyra plugins.
//!
//! A plugin is a WebAssembly component that exports blocks through the WIT
//! package `decyra:plugin@1.0.0` (see `wit/` in this repository). Each block
//! declares a [`Contract`] (typed inputs, outputs and parameters) and runs
//! on [`Args`], answering [`Outputs`]:
//!
//! ```ignore
//! use decyra_plugin::{Args, Block, Contract, Failure, Kind, Outputs};
//!
//! struct Double;
//!
//! impl Block for Double {
//!     fn contract() -> Contract {
//!         Contract::new("double", "1.0.0", "Twice the input.")
//!             .input("x", Kind::Number, "a number")
//!             .output("y", Kind::Number, "x times two")
//!     }
//!
//!     fn run(args: &Args) -> Result<Outputs, Failure> {
//!         Ok(Outputs::new().set("y", args.number("x")? * 2.0))
//!     }
//! }
//!
//! decyra_plugin::plugin!(Double);
//! ```
//!
//! Capabilities (shared tables, data sources, HTTP, secrets, host
//! mathematics) are in [`host`]. A component imports only the ones it
//! calls; the host grants them per plugin from the pipeline configuration.

mod args;
mod contract;
pub mod host;
#[doc(hidden)]
pub mod runtime;
mod value;

pub use args::{Args, Outputs};
pub use contract::{Contract, Port};
pub use value::Value;

/// The kind of a port: number, text, boolean, list, vector, record or any.
pub use bindings::decyra::plugin::types::ValueKind as Kind;

/// Why a block or a host call failed: a stable code and a message.
pub use bindings::decyra::plugin::types::Failure;

/// The WIT version this SDK implements.
pub const WIT_VERSION: &str = "decyra:plugin@1.0.0";

#[doc(hidden)]
#[allow(missing_docs, clippy::all, clippy::pedantic)]
pub mod bindings {
    wit_bindgen::generate!({
        path: "../../wit",
        world: "plugin",
        pub_export_macro: true,
        export_macro_name: "__export_bindings",
        default_bindings_module: "decyra_plugin::bindings",
    });
}

/// A block: its contract and how it runs.
pub trait Block {
    /// The block's contract; asked once per instance.
    fn contract() -> Contract;
    /// One run. Required inputs are present and of their declared kind.
    fn run(args: &Args) -> Result<Outputs, Failure>;
}

impl Failure {
    /// A failure with `code` (kebab case) and `message`.
    pub fn new(code: &str, message: impl Into<String>) -> Self {
        Self {
            code: code.to_owned(),
            message: message.into(),
        }
    }

    /// An input or parameter the block cannot use (`invalid-input`).
    pub fn invalid_input(message: impl Into<String>) -> Self {
        Self::new("invalid-input", message)
    }
}

/// Exports the listed blocks as this component's plugin. Call it once per
/// crate; the order of the blocks is their number on the wire.
#[macro_export]
macro_rules! plugin {
    ($($block:ty),+ $(,)?) => {
        struct DecyraPlugin;

        impl DecyraPlugin {
            fn contracts() -> &'static [$crate::Contract] {
                static CONTRACTS: ::std::sync::OnceLock<::std::vec::Vec<$crate::Contract>> =
                    ::std::sync::OnceLock::new();
                CONTRACTS.get_or_init(|| ::std::vec![$(<$block as $crate::Block>::contract()),+])
            }
        }

        impl $crate::bindings::exports::decyra::plugin::block::Guest for DecyraPlugin {
            fn describe() -> ::std::vec::Vec<$crate::bindings::exports::decyra::plugin::block::Contract> {
                $crate::runtime::describe(Self::contracts())
            }

            fn run(
                block: u32,
                inputs: ::std::vec::Vec<$crate::runtime::Tree>,
                params: ::std::vec::Vec<$crate::runtime::Tree>,
            ) -> ::std::result::Result<::std::vec::Vec<$crate::runtime::Tree>, $crate::Failure> {
                let runs: &[$crate::runtime::Run] = &[$(<$block as $crate::Block>::run),+];
                $crate::runtime::run(Self::contracts(), runs, block, &inputs, &params)
            }
        }

        $crate::bindings::__export_bindings!(DecyraPlugin with_types_in $crate::bindings);
    };
}
