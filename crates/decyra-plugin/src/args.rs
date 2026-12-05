//! What a block gets ([`Args`]) and what it answers ([`Outputs`]).

use crate::{Contract, Failure, Value};

static ABSENT: Value = Value::Absent;

/// The inputs and parameters of one run, by name.
#[derive(Debug)]
pub struct Args<'a> {
    pub(crate) contract: &'a Contract,
    pub(crate) inputs: Vec<Value>,
    pub(crate) params: Vec<Value>,
}

impl Args<'_> {
    /// The input `name`; absent if not given or not declared.
    #[must_use]
    pub fn input(&self, name: &str) -> &Value {
        find(&self.contract.inputs, &self.inputs, name)
    }

    /// The parameter `name`; absent if not given or not declared.
    #[must_use]
    pub fn param(&self, name: &str) -> &Value {
        find(&self.contract.params, &self.params, name)
    }

    /// The input, or else the parameter, `name`.
    #[must_use]
    pub fn get(&self, name: &str) -> &Value {
        match self.input(name) {
            Value::Absent => self.param(name),
            value => value,
        }
    }

    /// A required number (input or parameter).
    pub fn number(&self, name: &str) -> Result<f64, Failure> {
        self.get(name)
            .as_number()
            .ok_or_else(|| wrong(name, "a number"))
    }

    /// A number, or `default` when absent.
    pub fn number_or(&self, name: &str, default: f64) -> Result<f64, Failure> {
        match self.get(name) {
            Value::Absent => Ok(default),
            _ => self.number(name),
        }
    }

    /// A required text (input or parameter).
    pub fn text(&self, name: &str) -> Result<&str, Failure> {
        self.get(name)
            .as_text()
            .ok_or_else(|| wrong(name, "a text"))
    }

    /// A text, or `default` when absent.
    pub fn text_or<'v>(&'v self, name: &str, default: &'v str) -> Result<&'v str, Failure> {
        match self.get(name) {
            Value::Absent => Ok(default),
            _ => self.text(name),
        }
    }

    /// A required boolean (input or parameter).
    pub fn boolean(&self, name: &str) -> Result<bool, Failure> {
        self.get(name)
            .as_bool()
            .ok_or_else(|| wrong(name, "a boolean"))
    }

    /// A required vector (input or parameter).
    pub fn vector(&self, name: &str) -> Result<&[f64], Failure> {
        self.get(name)
            .as_vector()
            .ok_or_else(|| wrong(name, "a vector"))
    }

    /// A required list (input or parameter).
    pub fn list(&self, name: &str) -> Result<&[Value], Failure> {
        self.get(name)
            .as_list()
            .ok_or_else(|| wrong(name, "a list"))
    }

    /// A required list of texts (input or parameter).
    pub fn texts(&self, name: &str) -> Result<Vec<&str>, Failure> {
        self.list(name)?
            .iter()
            .map(|item| item.as_text().ok_or_else(|| wrong(name, "a list of texts")))
            .collect()
    }
}

fn find<'v>(ports: &[crate::Port], values: &'v [Value], name: &str) -> &'v Value {
    ports
        .iter()
        .position(|port| port.name == name)
        .and_then(|at| values.get(at))
        .unwrap_or(&ABSENT)
}

fn wrong(name: &str, expected: &str) -> Failure {
    Failure::invalid_input(format!("'{name}' must be {expected}"))
}

/// The outputs of one run, by name.
#[derive(Debug, Default)]
pub struct Outputs {
    pub(crate) values: Vec<(&'static str, Value)>,
}

impl Outputs {
    /// No outputs yet.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Sets output `name`.
    #[must_use]
    pub fn set(mut self, name: &'static str, value: impl Into<Value>) -> Self {
        self.values.push((name, value.into()));
        self
    }
}
