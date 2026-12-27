use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Note {
    pub id: String,
    pub title: String,
    pub body: String,
    pub created_at: i64,
    pub updated_at: i64,
    pub notebook_id: Option<String>,
    pub tags: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NoteSummary {
    pub id: String,
    pub title: String,
    pub preview: String,
    pub updated_at: i64,
    pub notebook_id: Option<String>,
    pub tags: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Notebook {
    pub id: String,
    pub name: String,
    pub created_at: i64,
    pub note_count: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Tag {
    pub id: String,
    pub name: String,
    pub note_count: i64,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct NoteFilter {
    pub query: Option<String>,
    pub notebook_id: Option<String>,
    pub tag: Option<String>,
    pub updated_after: Option<i64>,
    pub updated_before: Option<i64>,
}

impl From<&Note> for NoteSummary {
    fn from(note: &Note) -> Self {
        NoteSummary {
            id: note.id.clone(),
            title: note.title.clone(),
            preview: preview(&note.body),
            updated_at: note.updated_at,
            notebook_id: note.notebook_id.clone(),
            tags: note.tags.clone(),
        }
    }
}

pub fn preview(body: &str) -> String {
    let collapsed = body.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut chars = collapsed.chars();
    let text: String = chars.by_ref().take(96).collect();
    if chars.next().is_some() {
        format!("{text}…")
    } else {
        text
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SyncNote {
    pub id: String,
    pub title: String,
    pub body: String,
    pub created_at: i64,
    pub updated_at: i64,
    pub version: i64,
    pub deleted_at: Option<i64>,
    pub notebook: Option<String>,
    pub tags: Vec<String>,
}
