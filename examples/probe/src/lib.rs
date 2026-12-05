//! Example plugin: one small block per capability. The harness tests build
//! it for `wasm32-wasip2` and run it against a fake host.

use decyra_plugin::host::{http, math, secret, source, tables::Table};
use decyra_plugin::{Args, Block, Contract, Failure, Kind, Outputs, Value};

/// Returns its input and parameter unchanged.
pub struct Echo;

impl Block for Echo {
    fn contract() -> Contract {
        Contract::new(
            "echo",
            "1.0.0",
            "Returns its input and parameter unchanged.",
        )
        .optional_input("value", Kind::Any, "anything")
        .optional_param("tag", Kind::Text, "a label")
        .optional_output("value", Kind::Any, "the input")
        .optional_output("tag", Kind::Text, "the parameter")
    }

    fn run(args: &Args) -> Result<Outputs, Failure> {
        Ok(Outputs::new()
            .set("value", args.input("value").clone())
            .set("tag", args.param("tag").clone()))
    }
}

/// A number from a shared table, and the rank of `x` in a vector cell.
pub struct Lookup;

impl Block for Lookup {
    fn contract() -> Contract {
        Contract::new("lookup", "1.0.0", "Reads a shared table.")
            .input("key", Kind::Text, "row key")
            .optional_input("x", Kind::Number, "value to rank")
            .param("table", Kind::Text, "table binding")
            .param("column", Kind::Text, "number column")
            .optional_param("knots", Kind::Text, "vector column for the rank")
            .optional_output("number", Kind::Number, "the cell")
            .optional_output("rank", Kind::Number, "elements <= x")
    }

    fn run(args: &Args) -> Result<Outputs, Failure> {
        let table = Table::open(args.text("table")?)?;
        let row = table.row(args.text("key")?);
        let cell = |name: &str| row.zip(table.column(name));
        let number = cell(args.text("column")?).and_then(|(r, c)| table.number(r, c));
        let rank = match (args.input("x").as_number(), args.param("knots").as_text()) {
            (Some(x), Some(knots)) => cell(knots).and_then(|(r, c)| table.rank(r, c, x)),
            _ => None,
        };
        Ok(Outputs::new()
            .set("number", number)
            .set("rank", rank.map(f64::from)))
    }
}

/// `ln`, `log1p` and `exp` from the host.
pub struct Math;

impl Block for Math {
    fn contract() -> Contract {
        Contract::new("math", "1.0.0", "Host mathematics.")
            .input("x", Kind::Number, "argument")
            .output("ln", Kind::Number, "ln x")
            .output("log1p", Kind::Number, "ln(1 + x)")
            .output("exp", Kind::Number, "e^x")
    }

    fn run(args: &Args) -> Result<Outputs, Failure> {
        let x = args.number("x")?;
        Ok(Outputs::new()
            .set("ln", math::ln(x))
            .set("log1p", math::log1p(x))
            .set("exp", math::exp(x)))
    }
}

/// Writes a record to a source and reads it back.
pub struct Store;

impl Block for Store {
    fn contract() -> Contract {
        Contract::new("store", "1.0.0", "Source write and read.")
            .input("key", Kind::Text, "record key")
            .optional_input("record", Kind::Record, "written when given")
            .param("source", Kind::Text, "source binding")
            .optional_output("record", Kind::Record, "read after the write")
    }

    fn run(args: &Args) -> Result<Outputs, Failure> {
        let (name, key) = (args.text("source")?, args.text("key")?);
        if let record @ Value::Record(_) = args.input("record") {
            source::write(name, key, record)?;
        }
        Ok(Outputs::new().set("record", source::read(name, key)?))
    }
}

/// A GET with a bearer token from a secret.
pub struct Fetch;

impl Block for Fetch {
    fn contract() -> Contract {
        Contract::new("fetch", "1.0.0", "HTTP GET with a secret header.")
            .param("url", Kind::Text, "target URL")
            .param("token", Kind::Text, "secret name")
            .output("status", Kind::Number, "HTTP status")
            .output("body", Kind::Text, "body as text")
    }

    fn run(args: &Args) -> Result<Outputs, Failure> {
        let token = secret::get(args.text("token")?)?;
        let response = http::send(&http::Request {
            method: "GET".into(),
            url: args.text("url")?.to_owned(),
            headers: vec![http::secret_header("authorization", token)],
            body: Vec::new(),
            timeout_ms: 1000,
        })?;
        Ok(Outputs::new()
            .set("status", f64::from(response.status))
            .set("body", String::from_utf8_lossy(&response.body).into_owned()))
    }
}

decyra_plugin::plugin!(Echo, Lookup, Math, Store, Fetch);
