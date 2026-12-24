use std::collections::HashMap;
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use rusqlite::types::Value;
use rusqlite::{Connection, OptionalExtension, params, params_from_iter};
use uuid::Uuid;

use crate::error::{Error, Result};
use crate::note::{Note, NoteFilter, NoteSummary, Notebook, Tag, preview};

const SCHEMA_VERSION: i64 = 2;

const SCHEMA: &str = "
CREATE TABLE notebooks (
    id TEXT PRIMARY KEY,
    name TEXT NOT NULL COLLATE NOCASE UNIQUE,
    created_at INTEGER NOT NULL
);

CREATE TABLE notes (
    id TEXT PRIMARY KEY,
    title TEXT NOT NULL DEFAULT '',
    body TEXT NOT NULL DEFAULT '',
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL,
    notebook_id TEXT REFERENCES notebooks(id) ON DELETE SET NULL
);

CREATE INDEX notes_updated_at ON notes (updated_at DESC);
CREATE INDEX notes_notebook ON notes (notebook_id);

CREATE TABLE tags (
    id TEXT PRIMARY KEY,
    name TEXT NOT NULL COLLATE NOCASE UNIQUE
);

CREATE TABLE note_tags (
    note_id TEXT NOT NULL REFERENCES notes(id) ON DELETE CASCADE,
    tag_id TEXT NOT NULL REFERENCES tags(id) ON DELETE CASCADE,
    PRIMARY KEY (note_id, tag_id)
);

CREATE INDEX note_tags_tag ON note_tags (tag_id);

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

const MIGRATION_V2: &str = "
CREATE TABLE notebooks (
    id TEXT PRIMARY KEY,
    name TEXT NOT NULL COLLATE NOCASE UNIQUE,
    created_at INTEGER NOT NULL
);

ALTER TABLE notes ADD COLUMN notebook_id TEXT REFERENCES notebooks(id) ON DELETE SET NULL;

CREATE INDEX notes_notebook ON notes (notebook_id);

CREATE TABLE tags (
    id TEXT PRIMARY KEY,
    name TEXT NOT NULL COLLATE NOCASE UNIQUE
);

CREATE TABLE note_tags (
    note_id TEXT NOT NULL REFERENCES notes(id) ON DELETE CASCADE,
    tag_id TEXT NOT NULL REFERENCES tags(id) ON DELETE CASCADE,
    PRIMARY KEY (note_id, tag_id)
);

CREATE INDEX note_tags_tag ON note_tags (tag_id);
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
        conn.pragma_update(None, "foreign_keys", "ON")?;
        let store = Self { conn };
        store.migrate()?;
        Ok(store)
    }

    fn migrate(&self) -> Result<()> {
        loop {
            let version: i64 = self
                .conn
                .query_row("PRAGMA user_version", [], |row| row.get(0))?;
            match version {
                0 => {
                    self.conn.execute_batch(SCHEMA)?;
                    self.conn
                        .pragma_update(None, "user_version", SCHEMA_VERSION)?;
                }
                1 => {
                    self.conn.execute_batch(MIGRATION_V2)?;
                    self.conn
                        .pragma_update(None, "user_version", SCHEMA_VERSION)?;
                }
                2 => return Ok(()),
                newer => return Err(Error::UnsupportedSchema(newer)),
            }
        }
    }

    pub fn list_notes(&self) -> Result<Vec<NoteSummary>> {
        self.query_notes(&NoteFilter::default())
    }

    pub fn search_notes(&self, query: &str) -> Result<Vec<NoteSummary>> {
        self.query_notes(&NoteFilter {
            query: Some(query.to_owned()),
            ..Default::default()
        })
    }

    pub fn query_notes(&self, filter: &NoteFilter) -> Result<Vec<NoteSummary>> {
        let mut sql =
            String::from("SELECT n.id, n.title, n.body, n.updated_at, n.notebook_id FROM notes n");
        let mut conditions: Vec<String> = Vec::new();
        let mut values: Vec<Value> = Vec::new();
        let mut ranked = false;

        if let Some(query) = filter
            .query
            .as_deref()
            .map(str::trim)
            .filter(|q| !q.is_empty())
        {
            let match_query = fts_query(query);
            if !match_query.is_empty() {
                sql.push_str(" JOIN notes_fts ON notes_fts.rowid = n.rowid");
                conditions.push("notes_fts MATCH ?".to_owned());
                values.push(Value::Text(match_query));
                ranked = true;
            }
        }
        if let Some(tag) = filter
            .tag
            .as_deref()
            .map(str::trim)
            .filter(|t| !t.is_empty())
        {
            sql.push_str(" JOIN note_tags nt ON nt.note_id = n.id JOIN tags t ON t.id = nt.tag_id");
            conditions.push("t.name = ? COLLATE NOCASE".to_owned());
            values.push(Value::Text(tag.to_owned()));
        }
        if let Some(notebook_id) = filter.notebook_id.as_deref() {
            conditions.push("n.notebook_id = ?".to_owned());
            values.push(Value::Text(notebook_id.to_owned()));
        }
        if let Some(after) = filter.updated_after {
            conditions.push("n.updated_at >= ?".to_owned());
            values.push(Value::Integer(after));
        }
        if let Some(before) = filter.updated_before {
            conditions.push("n.updated_at < ?".to_owned());
            values.push(Value::Integer(before));
        }
        if !conditions.is_empty() {
            sql.push_str(" WHERE ");
            sql.push_str(&conditions.join(" AND "));
        }
        sql.push_str(if ranked {
            " ORDER BY bm25(notes_fts), n.updated_at DESC, n.rowid DESC"
        } else {
            " ORDER BY n.updated_at DESC, n.rowid DESC"
        });

        let mut statement = self.conn.prepare(&sql)?;
        let rows = statement.query_map(params_from_iter(values.iter()), |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, i64>(3)?,
                row.get::<_, Option<String>>(4)?,
            ))
        })?;
        let mut raw = Vec::new();
        for row in rows {
            raw.push(row?);
        }
        let mut tags = self.tags_by_note()?;
        Ok(raw
            .into_iter()
            .map(|(id, title, body, updated_at, notebook_id)| NoteSummary {
                tags: tags.remove(&id).unwrap_or_default(),
                id,
                title,
                preview: preview(&body),
                updated_at,
                notebook_id,
            })
            .collect())
    }

    pub fn get_note(&self, id: &str) -> Result<Option<Note>> {
        let note = self
            .conn
            .query_row(
                "SELECT id, title, body, created_at, updated_at, notebook_id
                 FROM notes WHERE id = ?1",
                params![id],
                |row| {
                    Ok(Note {
                        id: row.get(0)?,
                        title: row.get(1)?,
                        body: row.get(2)?,
                        created_at: row.get(3)?,
                        updated_at: row.get(4)?,
                        notebook_id: row.get(5)?,
                        tags: Vec::new(),
                    })
                },
            )
            .optional()?;
        Ok(note.map(|mut note| {
            note.tags = self.tags_for_note(&note.id).unwrap_or_default();
            note
        }))
    }

    pub fn create_note(&self, title: &str, body: &str) -> Result<Note> {
        let now = now();
        let note = Note {
            id: Uuid::new_v4().to_string(),
            title: title.to_owned(),
            body: body.to_owned(),
            created_at: now,
            updated_at: now,
            notebook_id: None,
            tags: Vec::new(),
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
        let existing = self
            .get_note(id)?
            .ok_or_else(|| Error::NotFound(id.to_owned()))?;
        let updated_at = now().max(existing.updated_at);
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
        if changed > 0 {
            self.conn.execute(
                "DELETE FROM tags WHERE id NOT IN (SELECT tag_id FROM note_tags)",
                [],
            )?;
        }
        Ok(changed > 0)
    }

    pub fn set_note_notebook(&self, note_id: &str, notebook_id: Option<&str>) -> Result<()> {
        let changed = self.conn.execute(
            "UPDATE notes SET notebook_id = ?2, updated_at = MAX(updated_at, ?3) WHERE id = ?1",
            params![note_id, notebook_id, now()],
        )?;
        if changed == 0 {
            return Err(Error::NotFound(note_id.to_owned()));
        }
        Ok(())
    }

    pub fn set_note_tags(&self, note_id: &str, tags: &[String]) -> Result<()> {
        if self.get_note(note_id)?.is_none() {
            return Err(Error::NotFound(note_id.to_owned()));
        }
        let mut cleaned: Vec<String> = Vec::new();
        for raw in tags {
            let name = raw.trim().trim_start_matches('#').trim();
            if name.is_empty() {
                continue;
            }
            if cleaned
                .iter()
                .any(|existing| existing.eq_ignore_ascii_case(name))
            {
                continue;
            }
            cleaned.push(name.to_owned());
        }

        self.conn
            .execute("DELETE FROM note_tags WHERE note_id = ?1", params![note_id])?;
        for name in &cleaned {
            let tag_id = match self
                .conn
                .query_row(
                    "SELECT id FROM tags WHERE name = ?1 COLLATE NOCASE",
                    params![name],
                    |row| row.get::<_, String>(0),
                )
                .optional()?
            {
                Some(id) => id,
                None => {
                    let id = Uuid::new_v4().to_string();
                    self.conn.execute(
                        "INSERT INTO tags (id, name) VALUES (?1, ?2)",
                        params![id, name],
                    )?;
                    id
                }
            };
            self.conn.execute(
                "INSERT OR IGNORE INTO note_tags (note_id, tag_id) VALUES (?1, ?2)",
                params![note_id, tag_id],
            )?;
        }
        self.conn.execute(
            "DELETE FROM tags WHERE id NOT IN (SELECT tag_id FROM note_tags)",
            [],
        )?;
        self.conn.execute(
            "UPDATE notes SET updated_at = MAX(updated_at, ?2) WHERE id = ?1",
            params![note_id, now()],
        )?;
        Ok(())
    }

    pub fn list_notebooks(&self) -> Result<Vec<Notebook>> {
        let mut statement = self.conn.prepare(
            "SELECT b.id, b.name, b.created_at,
                    (SELECT COUNT(*) FROM notes n WHERE n.notebook_id = b.id)
             FROM notebooks b
             ORDER BY b.name COLLATE NOCASE",
        )?;
        let rows = statement.query_map([], |row| {
            Ok(Notebook {
                id: row.get(0)?,
                name: row.get(1)?,
                created_at: row.get(2)?,
                note_count: row.get(3)?,
            })
        })?;
        rows.collect::<std::result::Result<Vec<_>, _>>()
            .map_err(Error::from)
    }

    pub fn find_notebook(&self, name: &str) -> Result<Option<Notebook>> {
        self.conn
            .query_row(
                "SELECT b.id, b.name, b.created_at,
                        (SELECT COUNT(*) FROM notes n WHERE n.notebook_id = b.id)
                 FROM notebooks b WHERE b.name = ?1 COLLATE NOCASE",
                params![name.trim()],
                |row| {
                    Ok(Notebook {
                        id: row.get(0)?,
                        name: row.get(1)?,
                        created_at: row.get(2)?,
                        note_count: row.get(3)?,
                    })
                },
            )
            .optional()
            .map_err(Error::from)
    }

    /// Creates a notebook, or returns the existing one whose name matches
    /// case-insensitively.
    pub fn create_notebook(&self, name: &str) -> Result<Notebook> {
        let name = name.trim();
        if name.is_empty() {
            return Err(Error::InvalidInput(
                "notebook name cannot be empty".to_owned(),
            ));
        }
        if let Some(existing) = self.find_notebook(name)? {
            return Ok(existing);
        }
        let notebook = Notebook {
            id: Uuid::new_v4().to_string(),
            name: name.to_owned(),
            created_at: now(),
            note_count: 0,
        };
        self.conn.execute(
            "INSERT INTO notebooks (id, name, created_at) VALUES (?1, ?2, ?3)",
            params![notebook.id, notebook.name, notebook.created_at],
        )?;
        Ok(notebook)
    }

    pub fn delete_notebook(&self, id: &str) -> Result<bool> {
        let changed = self
            .conn
            .execute("DELETE FROM notebooks WHERE id = ?1", params![id])?;
        Ok(changed > 0)
    }

    pub fn list_tags(&self) -> Result<Vec<Tag>> {
        let mut statement = self.conn.prepare(
            "SELECT t.id, t.name, COUNT(nt.note_id)
             FROM tags t
             LEFT JOIN note_tags nt ON nt.tag_id = t.id
             GROUP BY t.id
             ORDER BY t.name COLLATE NOCASE",
        )?;
        let rows = statement.query_map([], |row| {
            Ok(Tag {
                id: row.get(0)?,
                name: row.get(1)?,
                note_count: row.get(2)?,
            })
        })?;
        rows.collect::<std::result::Result<Vec<_>, _>>()
            .map_err(Error::from)
    }

    fn tags_for_note(&self, note_id: &str) -> Result<Vec<String>> {
        let mut statement = self.conn.prepare(
            "SELECT t.name FROM note_tags nt
             JOIN tags t ON t.id = nt.tag_id
             WHERE nt.note_id = ?1
             ORDER BY t.name COLLATE NOCASE",
        )?;
        let rows = statement.query_map(params![note_id], |row| row.get::<_, String>(0))?;
        rows.collect::<std::result::Result<Vec<_>, _>>()
            .map_err(Error::from)
    }

    fn tags_by_note(&self) -> Result<HashMap<String, Vec<String>>> {
        let mut statement = self.conn.prepare(
            "SELECT nt.note_id, t.name FROM note_tags nt
             JOIN tags t ON t.id = nt.tag_id
             ORDER BY t.name COLLATE NOCASE",
        )?;
        let rows = statement.query_map([], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
        })?;
        let mut map: HashMap<String, Vec<String>> = HashMap::new();
        for row in rows {
            let (note_id, name) = row?;
            map.entry(note_id).or_default().push(name);
        }
        Ok(map)
    }

    /// Changes whenever another connection (for example the MCP server) commits a write.
    pub fn external_revision(&self) -> Result<i64> {
        self.conn
            .pragma_query_value(None, "data_version", |row| row.get(0))
            .map_err(Error::from)
    }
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

    #[test]
    fn notebooks_group_and_survive_note_changes() {
        let store = Store::open_in_memory().unwrap();
        let work = store.create_notebook("Work").unwrap();
        assert_eq!(store.create_notebook(" work ").unwrap().id, work.id);
        assert!(matches!(
            store.create_notebook("   "),
            Err(Error::InvalidInput(_))
        ));

        let note = store.create_note("Standup", "notes").unwrap();
        store.set_note_notebook(&note.id, Some(&work.id)).unwrap();
        let loaded = store.get_note(&note.id).unwrap().unwrap();
        assert_eq!(loaded.notebook_id.as_deref(), Some(work.id.as_str()));

        let notebooks = store.list_notebooks().unwrap();
        assert_eq!(notebooks.len(), 1);
        assert_eq!(notebooks[0].note_count, 1);

        let filtered = store
            .query_notes(&NoteFilter {
                notebook_id: Some(work.id.clone()),
                ..Default::default()
            })
            .unwrap();
        assert_eq!(filtered.len(), 1);
        assert_eq!(filtered[0].id, note.id);

        assert!(store.delete_notebook(&work.id).unwrap());
        let loaded = store.get_note(&note.id).unwrap().unwrap();
        assert_eq!(loaded.notebook_id, None);
        assert!(store.list_notebooks().unwrap().is_empty());
        assert!(!store.delete_notebook(&work.id).unwrap());
    }

    #[test]
    fn tags_are_normalized_filterable_and_cleaned_up() {
        let store = Store::open_in_memory().unwrap();
        let note = store.create_note("Recipe", "pasta").unwrap();
        let other = store.create_note("Trip", "pack").unwrap();

        store
            .set_note_tags(
                &note.id,
                &[" #food ".into(), "Quick".into(), "food".into(), "".into()],
            )
            .unwrap();
        store.set_note_tags(&other.id, &["travel".into()]).unwrap();

        let loaded = store.get_note(&note.id).unwrap().unwrap();
        assert_eq!(loaded.tags, vec!["food".to_owned(), "Quick".to_owned()]);

        let tags = store.list_tags().unwrap();
        assert_eq!(tags.len(), 3);
        let food = tags.iter().find(|tag| tag.name == "food").unwrap();
        assert_eq!(food.note_count, 1);

        let by_tag = store
            .query_notes(&NoteFilter {
                tag: Some("FOOD".into()),
                ..Default::default()
            })
            .unwrap();
        assert_eq!(by_tag.len(), 1);
        assert_eq!(by_tag[0].id, note.id);
        assert_eq!(by_tag[0].tags, loaded.tags);

        store.set_note_tags(&note.id, &[]).unwrap();
        assert!(store.get_note(&note.id).unwrap().unwrap().tags.is_empty());
        let tags = store.list_tags().unwrap();
        assert_eq!(tags.len(), 1);
        assert_eq!(tags[0].name, "travel");
        assert!(matches!(
            store.set_note_tags("missing", &["x".into()]),
            Err(Error::NotFound(_))
        ));
    }

    #[test]
    fn combined_query_filters_search_tag_and_notebook() {
        let store = Store::open_in_memory().unwrap();
        let notebook = store.create_notebook("Ideas").unwrap();
        let note = store
            .create_note("Kite", "fly a kite in the breeze")
            .unwrap();
        store
            .set_note_notebook(&note.id, Some(&notebook.id))
            .unwrap();
        store.set_note_tags(&note.id, &["outside".into()]).unwrap();

        let found = store
            .query_notes(&NoteFilter {
                query: Some("breeze".into()),
                notebook_id: Some(notebook.id.clone()),
                tag: Some("outside".into()),
                ..Default::default()
            })
            .unwrap();
        assert_eq!(found.len(), 1);

        let e = store
            .query_notes(&NoteFilter {
                query: Some("breeze".into()),
                notebook_id: Some(notebook.id.clone()),
                tag: Some("inside".into()),
                ..Default::default()
            })
            .unwrap();
        assert!(e.is_empty());
    }

    #[test]
    fn filters_by_updated_date_range() {
        let store = Store::open_in_memory().unwrap();
        let note = store.create_note("Kite", "fly a kite").unwrap();
        store
            .conn
            .execute(
                "UPDATE notes SET updated_at = 1000 WHERE id = ?1",
                params![note.id],
            )
            .unwrap();
        let future = store.create_note("Later", "after").unwrap();
        store
            .conn
            .execute(
                "UPDATE notes SET updated_at = 5000 WHERE id = ?1",
                params![future.id],
            )
            .unwrap();

        let between = store
            .query_notes(&NoteFilter {
                updated_after: Some(500),
                updated_before: Some(2000),
                ..Default::default()
            })
            .unwrap();
        assert_eq!(between.len(), 1);
        assert_eq!(between[0].id, note.id);

        let after = store
            .query_notes(&NoteFilter {
                updated_after: Some(2000),
                ..Default::default()
            })
            .unwrap();
        assert_eq!(after.len(), 1);
        assert_eq!(after[0].id, future.id);
    }

    #[test]
    fn migrates_version_one_database() {
        let dir = std::env::temp_dir().join(format!("zephyr-test-{}", Uuid::new_v4()));
        let path = dir.join("notes.db");
        std::fs::create_dir_all(&dir).unwrap();
        {
            let conn = Connection::open(&path).unwrap();
            conn.execute_batch(
                "CREATE TABLE notes (
                    id TEXT PRIMARY KEY,
                    title TEXT NOT NULL DEFAULT '',
                    body TEXT NOT NULL DEFAULT '',
                    created_at INTEGER NOT NULL,
                    updated_at INTEGER NOT NULL
                );
                CREATE INDEX notes_updated_at ON notes (updated_at DESC);
                CREATE VIRTUAL TABLE notes_fts USING fts5(
                    title, body, content = 'notes', content_rowid = 'rowid'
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
                INSERT INTO notes (id, title, body, created_at, updated_at)
                VALUES ('old-1', 'Old note', 'still here', 1, 1);
                PRAGMA user_version = 1;",
            )
            .unwrap();
        }

        let store = Store::open(&path).unwrap();
        let note = store.get_note("old-1").unwrap().unwrap();
        assert_eq!(note.title, "Old note");
        assert_eq!(note.notebook_id, None);
        assert!(note.tags.is_empty());
        assert_eq!(store.search_notes("still").unwrap().len(), 1);

        let notebook = store.create_notebook("Archive").unwrap();
        store
            .set_note_notebook("old-1", Some(&notebook.id))
            .unwrap();
        store.set_note_tags("old-1", &["legacy".into()]).unwrap();
        assert_eq!(
            store.get_note("old-1").unwrap().unwrap().tags,
            vec!["legacy"]
        );
        drop(store);
        std::fs::remove_dir_all(dir).unwrap();
    }
}
