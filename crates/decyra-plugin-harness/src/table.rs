//! A shared table as the host holds it: rows by key, columns by name,
//! sparse cells per row (count tables have many columns, few per row).

use std::collections::HashMap;

use serde_json::{Map, Value as Json};

/// One cell.
#[derive(Debug, Clone, PartialEq)]
pub enum Cell {
    /// A number.
    Number(f64),
    /// A text.
    Text(String),
    /// Numbers, e.g. ascending knots.
    Vector(Vec<f64>),
}

/// A table of rows with sparse cells.
#[derive(Debug, Clone, Default)]
pub struct Table {
    columns: HashMap<String, u32>,
    names: Vec<String>,
    keys: HashMap<String, u32>,
    rows: Vec<Vec<(u32, Cell)>>,
}

impl Table {
    /// A table from JSON `{key: {column: number | text | [numbers] | null}}`.
    pub fn from_json(rows: &Map<String, Json>) -> Result<Self, String> {
        let mut table = Self::default();
        for (key, row) in rows {
            let Json::Object(cells) = row else {
                return Err(format!("row '{key}' must be an object"));
            };
            let mut parsed = Vec::with_capacity(cells.len());
            for (column, json) in cells {
                if let Some(cell) =
                    cell(json).map_err(|e| format!("row '{key}', column '{column}': {e}"))?
                {
                    parsed.push((table.intern(column), cell));
                }
            }
            table.insert(key, parsed);
        }
        Ok(table)
    }

    fn intern(&mut self, column: &str) -> u32 {
        if let Some(at) = self.columns.get(column) {
            return *at;
        }
        let at = u32::try_from(self.names.len()).unwrap_or(u32::MAX);
        self.columns.insert(column.to_owned(), at);
        self.names.push(column.to_owned());
        at
    }

    fn insert(&mut self, key: &str, mut cells: Vec<(u32, Cell)>) {
        cells.sort_by_key(|(column, _)| *column);
        let at = u32::try_from(self.rows.len()).unwrap_or(u32::MAX);
        self.keys.insert(key.to_owned(), at);
        self.rows.push(cells);
    }

    /// The index of column `name`.
    #[must_use]
    pub fn column(&self, name: &str) -> Option<u32> {
        self.columns.get(name).copied()
    }

    /// The name of column `at`.
    #[must_use]
    pub fn column_name(&self, at: u32) -> Option<&str> {
        self.names.get(at as usize).map(String::as_str)
    }

    /// The index of the row with `key`.
    #[must_use]
    pub fn row(&self, key: &str) -> Option<u32> {
        self.keys.get(key).copied()
    }

    /// The cell at `row`, `column`.
    #[must_use]
    pub fn cell(&self, row: u32, column: u32) -> Option<&Cell> {
        let cells = self.rows.get(row as usize)?;
        let at = cells.binary_search_by_key(&column, |(c, _)| *c).ok()?;
        Some(&cells[at].1)
    }

    /// All cells of `row`, by column index.
    #[must_use]
    pub fn cells(&self, row: u32) -> &[(u32, Cell)] {
        self.rows.get(row as usize).map_or(&[], Vec::as_slice)
    }
}

fn cell(json: &Json) -> Result<Option<Cell>, String> {
    Ok(Some(match json {
        Json::Null => return Ok(None),
        Json::Number(n) => Cell::Number(n.as_f64().ok_or("not an f64")?),
        Json::String(t) => Cell::Text(t.clone()),
        Json::Array(items) => Cell::Vector(
            items
                .iter()
                .map(|i| {
                    i.as_f64()
                        .ok_or_else(|| "vector of numbers expected".to_owned())
                })
                .collect::<Result<_, _>>()?,
        ),
        _ => return Err("number, text, vector or null expected".into()),
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rows_columns_and_sparse_cells() {
        let json =
            serde_json::json!({"a": {"n": 3, "u": [1.0, 2.0], "s": "x", "z": null}, "b": {"n": 4}});
        let table = Table::from_json(json.as_object().expect("object")).expect("valid");
        let (a, b, n, u) = (
            table.row("a").expect("a"),
            table.row("b").expect("b"),
            table.column("n").expect("n"),
            table.column("u").expect("u"),
        );
        assert_eq!(table.cell(a, n), Some(&Cell::Number(3.0)));
        assert_eq!(table.cell(b, n), Some(&Cell::Number(4.0)));
        assert_eq!(table.cell(a, u), Some(&Cell::Vector(vec![1.0, 2.0])));
        assert_eq!(table.cell(b, u), None);
        assert_eq!(table.column("z"), None, "null cells are left out");
        assert!(
            Table::from_json(serde_json::json!({"a": 1}).as_object().expect("object")).is_err()
        );
    }
}
