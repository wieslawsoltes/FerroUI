//! The stable IDs of the model: append-only tables, one line per ID, so that an ID never changes
//! once it is given. A crate has an ID (`bindings/model/ids/crates.txt`) and each item of a crate
//! has an ID in the table of its crate (`bindings/model/ids/<crate>.txt`); the ID of an item in
//! the model is `crate ID << 20 | item ID`. An item that goes away keeps its line, so its ID is
//! never given to another item.
//!
//! After a merge of two branches that both added lines, the table can hold an ID twice: the
//! second line of the ID is given the next free ID when the table is written again, and the
//! tool says which.

use std::collections::{HashMap, HashSet};

/// The bits of an item ID inside the ID of the model.
pub const ITEM_BITS: u32 = 20;

/// An append-only table of keys.
#[derive(Debug, Default)]
pub struct IdTable {
    /// (ID, key) in the order of the file.
    entries: Vec<(u32, String)>,
    by_key: HashMap<String, u32>,
    next: u32,
    /// What the table changed while it was read or extended.
    pub notes: Vec<String>,
    header: String,
}

impl IdTable {
    /// Reads a table; `text` is `None` for a table that does not exist yet.
    pub fn parse(text: Option<&str>, header: &str) -> IdTable {
        let mut table = IdTable {
            header: header.to_string(),
            next: 1,
            ..IdTable::default()
        };
        let mut used = HashSet::new();
        let mut moved = Vec::new();
        for line in text.unwrap_or_default().lines() {
            if line.starts_with('#') || line.trim().is_empty() {
                continue;
            }
            let Some((id, key)) = line.split_once('\t') else {
                continue;
            };
            let Ok(id) = id.trim().parse::<u32>() else {
                continue;
            };
            if table.by_key.contains_key(key) {
                table
                    .notes
                    .push(format!("`{key}` was listed twice: its first ID is kept"));
                continue;
            }
            if !used.insert(id) {
                moved.push(key.to_string());
                continue;
            }
            table.next = table.next.max(id + 1);
            table.by_key.insert(key.to_string(), id);
            table.entries.push((id, key.to_string()));
        }
        for key in moved {
            let id = table.id(&key);
            table.notes.push(format!(
                "`{key}` had an ID another key has (a merge of two branches): it is now {id}"
            ));
        }
        table
    }

    /// The ID of `key`, given now when it has none.
    pub fn id(&mut self, key: &str) -> u32 {
        if let Some(&id) = self.by_key.get(key) {
            return id;
        }
        let id = self.next;
        self.next += 1;
        self.by_key.insert(key.to_string(), id);
        self.entries.push((id, key.to_string()));
        id
    }

    /// The ID of `key`, if it has one.
    pub fn get(&self, key: &str) -> Option<u32> {
        self.by_key.get(key).copied()
    }

    /// The table as text.
    pub fn text(&self) -> String {
        let mut out = String::new();
        for line in self.header.lines() {
            out.push_str("# ");
            out.push_str(line);
            out.push('\n');
        }
        for (id, key) in &self.entries {
            out.push_str(&id.to_string());
            out.push('\t');
            out.push_str(key);
            out.push('\n');
        }
        out
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}

/// The ID of an item in the model.
pub fn item_id(crate_id: u32, item_id: u32) -> i64 {
    (i64::from(crate_id) << ITEM_BITS) | i64::from(item_id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_are_appended_and_never_change() {
        let mut table = IdTable::parse(Some("# header\n1\ta\n2\tb\n"), "header");
        assert_eq!(table.id("b"), 2);
        assert_eq!(table.id("c"), 3);
        assert_eq!(table.text(), "# header\n1\ta\n2\tb\n3\tc\n");
    }

    #[test]
    fn a_merge_that_gave_an_id_twice_moves_the_second_key() {
        let mut table = IdTable::parse(Some("1\ta\n2\tb\n2\tc\n"), "t");
        assert_eq!(table.get("b"), Some(2));
        assert_eq!(table.get("c"), Some(3));
        assert_eq!(table.id("d"), 4);
        assert_eq!(table.notes.len(), 1);
    }
}
