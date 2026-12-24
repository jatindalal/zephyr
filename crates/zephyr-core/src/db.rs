use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use rusqlite::{Connection, OptionalExtension, params};
use uuid::Uuid;

use crate::error::{Error, Result};
use crate::note::{Note, NoteSummary};

const SCHEMA_VERSION: i64 = 1;

const SCHEMA: &str = "
CREATE TABLE notes (
    id TEXT PRIMARY KEY,
    title TEXT NOT NULL DEFAULT '',
    body TEXT NOT NULL DEFAULT '',
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL
);

CREATE INDEX notes_updated_at ON notes (updated_at DESC);

CREATE VIRTUAL TABLE notes_fts USING fts5(
    title,
    body,
    content = 'notes',
    content_rowid = 'rowid'
);

CREATE TRIGGER notes_after_insert AFTER INSERT ON notes BEGIN
    INSERT INTO notes_fts (rowid, title, body) VALUES (new.rowid, new.title, new.body);
END;

CREATE TRIGGER notes_after_delete AFTER DELETE ON notes BEGIN
    INSERT INTO notes_fts (notes_fts, rowid, title, body)
    VALUES ('delete', old.rowid, old.title, old.body);
END;

CREATE TRIGGER notes_after_update AFTER UPDATE ON notes BEGIN
    INSERT INTO notes_fts (notes_fts, rowid, title, body)
    VALUES ('delete', old.rowid, old.title, old.body);
    INSERT INTO notes_fts (rowid, title, body) VALUES (new.rowid, new.title, new.body);
END;
";

pub struct Store {
    conn: Connection,
}

impl Store {
    pub fn open(path: &Path) -> Result<Self> {
        if let Some(parent) = path.parent()
            && !parent.as_os_str().is_empty()
        {
            std::fs::create_dir_all(parent).map_err(|error| {
                Error::Sqlite(rusqlite::Error::SqliteFailure(
                    rusqlite::ffi::Error::new(rusqlite::ffi::SQLITE_CANTOPEN),
                    Some(error.to_string()),
                ))
            })?;
        }
        Self::from_connection(Connection::open(path)?)
    }

    pub fn open_in_memory() -> Result<Self> {
        Self::from_connection(Connection::open_in_memory()?)
    }

    fn from_connection(conn: Connection) -> Result<Self> {
        conn.pragma_update(None, "journal_mode", "WAL")?;
        conn.pragma_update(None, "synchronous", "NORMAL")?;
        conn.pragma_update(None, "busy_timeout", 5000)?;
        let store = Self { conn };
        store.migrate()?;
        Ok(store)
    }

    fn migrate(&self) -> Result<()> {
        let version: i64 = self
            .conn
            .query_row("PRAGMA user_version", [], |row| row.get(0))?;
        match version {
            0 => {
                self.conn.execute_batch(SCHEMA)?;
                self.conn
                    .pragma_update(None, "user_version", SCHEMA_VERSION)?;
                Ok(())
            }
            1 => Ok(()),
            newer => Err(Error::UnsupportedSchema(newer)),
        }
    }

    pub fn list_notes(&self) -> Result<Vec<NoteSummary>> {
        let mut statement = self.conn.prepare(
            "SELECT id, title, body, updated_at FROM notes
             ORDER BY updated_at DESC, rowid DESC",
        )?;
        let rows = statement.query_map([], |row| {
            let note = Note {
                id: row.get(0)?,
                title: row.get(1)?,
                body: row.get(2)?,
                created_at: 0,
                updated_at: row.get(3)?,
            };
            Ok(NoteSummary::from(&note))
        })?;
        rows.collect::<std::result::Result<Vec<_>, _>>()
            .map_err(Error::from)
    }

    pub fn search_notes(&self, query: &str) -> Result<Vec<NoteSummary>> {
        let match_query = fts_query(query);
        if match_query.is_empty() {
            return self.list_notes();
        }
        let mut statement = self.conn.prepare(
            "SELECT n.id, n.title, n.body, n.updated_at
             FROM notes_fts
             JOIN notes n ON n.rowid = notes_fts.rowid
             WHERE notes_fts MATCH ?1
             ORDER BY bm25(notes_fts), n.updated_at DESC",
        )?;
        let rows = statement.query_map(params![match_query], |row| {
            let note = Note {
                id: row.get(0)?,
                title: row.get(1)?,
                body: row.get(2)?,
                created_at: 0,
                updated_at: row.get(3)?,
            };
            Ok(NoteSummary::from(&note))
        })?;
        rows.collect::<std::result::Result<Vec<_>, _>>()
            .map_err(Error::from)
    }

    pub fn get_note(&self, id: &str) -> Result<Option<Note>> {
        self.conn
            .query_row(
                "SELECT id, title, body, created_at, updated_at FROM notes WHERE id = ?1",
                params![id],
                note_from_row,
            )
            .optional()
            .map_err(Error::from)
    }

    pub fn create_note(&self, title: &str, body: &str) -> Result<Note> {
        let now = now();
        let note = Note {
            id: Uuid::new_v4().to_string(),
            title: title.to_owned(),
            body: body.to_owned(),
            created_at: now,
            updated_at: now,
        };
        self.conn.execute(
            "INSERT INTO notes (id, title, body, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5)",
            params![
                note.id,
                note.title,
                note.body,
                note.created_at,
                note.updated_at
            ],
        )?;
        Ok(note)
    }

    pub fn update_note(&self, id: &str, title: &str, body: &str) -> Result<Note> {
        let updated_at = now().max(
            self.get_note(id)?
                .ok_or_else(|| Error::NotFound(id.to_owned()))?
                .updated_at,
        );
        let changed = self.conn.execute(
            "UPDATE notes SET title = ?2, body = ?3, updated_at = ?4 WHERE id = ?1",
            params![id, title, body, updated_at],
        )?;
        if changed == 0 {
            return Err(Error::NotFound(id.to_owned()));
        }
        self.get_note(id)?
            .ok_or_else(|| Error::NotFound(id.to_owned()))
    }

    pub fn delete_note(&self, id: &str) -> Result<bool> {
        let changed = self
            .conn
            .execute("DELETE FROM notes WHERE id = ?1", params![id])?;
        Ok(changed > 0)
    }

    /// Changes whenever another connection (for example the MCP server) commits a write.
    pub fn external_revision(&self) -> Result<i64> {
        self.conn
            .pragma_query_value(None, "data_version", |row| row.get(0))
            .map_err(Error::from)
    }
}

fn note_from_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<Note> {
    Ok(Note {
        id: row.get(0)?,
        title: row.get(1)?,
        body: row.get(2)?,
        created_at: row.get(3)?,
        updated_at: row.get(4)?,
    })
}

fn fts_query(raw: &str) -> String {
    raw.split_whitespace()
        .map(|token| format!("\"{}\"*", token.replace('"', "\"\"")))
        .collect::<Vec<_>>()
        .join(" ")
}

fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_secs() as i64)
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crud_roundtrip() {
        let store = Store::open_in_memory().unwrap();

        let created = store.create_note("Groceries", "milk\neggs").unwrap();
        assert_eq!(store.get_note(&created.id).unwrap(), Some(created.clone()));
        assert_eq!(store.list_notes().unwrap().len(), 1);

        let updated = store
            .update_note(&created.id, "Groceries", "milk\neggs\nbread")
            .unwrap();
        assert_eq!(updated.title, "Groceries");
        assert!(updated.body.ends_with("bread"));
        assert!(updated.updated_at >= created.updated_at);

        assert!(store.delete_note(&created.id).unwrap());
        assert_eq!(store.get_note(&created.id).unwrap(), None);
        assert!(!store.delete_note(&created.id).unwrap());
    }

    #[test]
    fn updates_and_deletes_keep_search_in_sync() {
        let store = Store::open_in_memory().unwrap();
        let note = store.create_note("Breeze", "a gentle wind").unwrap();
        let other = store.create_note("Rust", "ownership notes").unwrap();

        let ids = |notes: Vec<NoteSummary>| notes.into_iter().map(|n| n.id).collect::<Vec<_>>();
        assert_eq!(
            ids(store.search_notes("breeze").unwrap()),
            vec![note.id.clone()]
        );
        assert_eq!(
            ids(store.search_notes("gent").unwrap()),
            vec![note.id.clone()]
        );

        store
            .update_note(&note.id, "Breeze", "a calm breeze from the sea")
            .unwrap();
        assert!(store.search_notes("wind").unwrap().is_empty());
        assert_eq!(
            ids(store.search_notes("sea").unwrap()),
            vec![note.id.clone()]
        );
        assert_eq!(
            ids(store.search_notes("rust").unwrap()),
            vec![other.id.clone()]
        );

        store.delete_note(&note.id).unwrap();
        assert!(store.search_notes("breeze").unwrap().is_empty());

        assert_eq!(store.search_notes("   ").unwrap().len(), 1);
    }

    #[test]
    fn search_escapes_fts_syntax() {
        let store = Store::open_in_memory().unwrap();
        let note = store
            .create_note("quotes", "she said \"hello\" (twice)")
            .unwrap();
        let found = store.search_notes("\"hello\"").unwrap();
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].id, note.id);
        assert!(store.search_notes("OR AND *").unwrap().is_empty());
    }

    #[test]
    fn missing_note_is_not_found() {
        let store = Store::open_in_memory().unwrap();
        assert!(matches!(
            store.update_note("missing", "t", "b"),
            Err(Error::NotFound(_))
        ));
        assert_eq!(store.get_note("missing").unwrap(), None);
    }

    #[test]
    fn opening_file_creates_directory_and_reuses_data() {
        let dir = std::env::temp_dir().join(format!("zephyr-test-{}", Uuid::new_v4()));
        let path = dir.join("nested/notes.db");
        {
            let store = Store::open(&path).unwrap();
            store.create_note("one", "first").unwrap();
        }
        let store = Store::open(&path).unwrap();
        assert_eq!(store.list_notes().unwrap().len(), 1);
        drop(store);
        std::fs::remove_dir_all(dir).unwrap();
    }
}
