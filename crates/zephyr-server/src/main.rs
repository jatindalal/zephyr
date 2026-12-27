use anyhow::Context as _;
use serde::Deserialize;
use serde_json::{Value, json};
use tiny_http::{Header, Request, Response, Server};
use zephyr_core::{NoteFilter, Store, SyncNote, default_db_path};

const JSON_TYPE: &str = "application/json; charset=utf-8";
const WEB_APP: &str = include_str!("../web/index.html");

type ApiResult = Result<(u16, String, &'static str), (u16, Value)>;

fn main() -> anyhow::Result<()> {
    let mut bind = "0.0.0.0:8787".to_owned();
    let mut db_path = default_db_path();
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--bind" | "-b" => bind = args.next().context("--bind requires an address")?,
            "--db" => db_path = args.next().context("--db requires a path")?.into(),
            "--help" | "-h" => {
                println!("usage: zephyr-server [--bind ADDR] [--db PATH]");
                return Ok(());
            }
            other => anyhow::bail!("unknown argument: {other}"),
        }
    }

    let store = Store::open(&db_path)
        .with_context(|| format!("failed to open database at {}", db_path.display()))?;
    let server =
        Server::http(&bind).map_err(|error| anyhow::anyhow!("could not bind {bind}: {error}"))?;
    eprintln!(
        "zephyr-server listening on http://{bind} (database: {})",
        db_path.display()
    );
    for request in server.incoming_requests() {
        if let Err(error) = handle(&store, request) {
            eprintln!("zephyr-server: request failed: {error}");
        }
    }
    Ok(())
}

fn handle(store: &Store, mut request: Request) -> std::io::Result<()> {
    let method = request.method().as_str().to_ascii_uppercase();
    let url = request.url().to_string();
    let (path, query) = match url.split_once('?') {
        Some((path, query)) => (path.to_owned(), query.to_owned()),
        None => (url.clone(), String::new()),
    };
    let mut body = String::new();
    if matches!(method.as_str(), "POST" | "PATCH" | "PUT") {
        request.as_reader().read_to_string(&mut body)?;
    }

    let result = route(store, &method, &path, &query, &body);
    match result {
        Ok((status, body, content_type)) => respond_text(request, status, content_type, body),
        Err((status, error)) => respond_text(request, status, JSON_TYPE, error.to_string()),
    }
}

fn route(store: &Store, method: &str, path: &str, query: &str, body: &str) -> ApiResult {
    match (method, path) {
        ("GET", "/") | ("GET", "/index.html") => {
            Ok((200, WEB_APP.to_owned(), "text/html; charset=utf-8"))
        }
        ("GET", "/api/health") => json_ok(json!({
            "ok": true,
            "name": "zephyr-server",
            "version": env!("CARGO_PKG_VERSION"),
        })),
        ("POST", "/api/sync") => sync_endpoint(store, body),
        ("GET", "/api/notes") => list_notes(store, query),
        ("POST", "/api/notes") => create_note(store, body),
        ("GET", "/api/notebooks") => {
            let notebooks = store.list_notebooks().map_err(db_error)?;
            json_ok(json!(notebooks))
        }
        ("POST", "/api/notebooks") => create_notebook(store, body),
        ("GET", "/api/tags") => {
            let tags = store.list_tags().map_err(db_error)?;
            json_ok(json!(tags))
        }
        _ => {
            if let Some(id) = path.strip_prefix("/api/notes/") {
                let id = decode_component(id);
                match method {
                    "GET" => get_note(store, &id),
                    "PATCH" | "PUT" => update_note(store, &id, body),
                    "DELETE" => delete_note(store, &id),
                    _ => Err((405, json!({ "error": "method not allowed" }))),
                }
            } else if let Some(id) = path.strip_prefix("/api/notebooks/") {
                let id = decode_component(id);
                match method {
                    "DELETE" => delete_notebook(store, &id),
                    _ => Err((405, json!({ "error": "method not allowed" }))),
                }
            } else {
                Err((404, json!({ "error": "not found" })))
            }
        }
    }
}

#[derive(Deserialize)]
struct SyncRequest {
    #[serde(default)]
    cursor: i64,
    #[serde(default)]
    changes: Vec<SyncNote>,
}

fn sync_endpoint(store: &Store, body: &str) -> ApiResult {
    let request: SyncRequest = parse_json(body)?;
    let mut resolutions: Vec<SyncNote> = Vec::new();
    for incoming in &request.changes {
        let (current, _) = store.merge_sync_note(incoming).map_err(db_error)?;
        if let Some(existing) = resolutions.iter_mut().find(|note| note.id == current.id) {
            *existing = current;
        } else {
            resolutions.push(current);
        }
    }
    let (cursor, changes) = store.sync_changes_since(request.cursor).map_err(db_error)?;
    json_ok(json!({
        "cursor": cursor,
        "changes": changes,
        "resolutions": resolutions,
    }))
}

fn list_notes(store: &Store, query: &str) -> ApiResult {
    let mut filter = NoteFilter {
        query: query_param(query, "q").filter(|value| !value.trim().is_empty()),
        tag: query_param(query, "tag").filter(|value| !value.trim().is_empty()),
        ..Default::default()
    };
    if let Some(notebook_id) = query_param(query, "notebook_id").filter(|value| !value.is_empty()) {
        filter.notebook_id = Some(notebook_id);
    } else if let Some(name) = query_param(query, "notebook").filter(|value| !value.is_empty()) {
        match store.find_notebook(&name).map_err(db_error)? {
            Some(notebook) => filter.notebook_id = Some(notebook.id),
            None => return json_ok(json!([])),
        }
    }
    let notes = store.query_notes(&filter).map_err(db_error)?;
    json_ok(json!(notes))
}

fn get_note(store: &Store, id: &str) -> ApiResult {
    match store.get_note(id).map_err(db_error)? {
        Some(note) => json_ok(json!(note)),
        None => Err((404, json!({ "error": "note not found" }))),
    }
}

fn create_note(store: &Store, body: &str) -> ApiResult {
    let value: Value = parse_json(body)?;
    let title = value.get("title").and_then(Value::as_str).unwrap_or("");
    let text = value.get("body").and_then(Value::as_str).unwrap_or("");
    let note = store.create_note(title, text).map_err(db_error)?;
    if let Some(notebook_id) = value
        .get("notebook_id")
        .and_then(Value::as_str)
        .filter(|id| !id.is_empty())
    {
        store
            .set_note_notebook(&note.id, Some(notebook_id))
            .map_err(db_error)?;
    }
    if let Some(tags) = value.get("tags").and_then(Value::as_array) {
        let tags: Vec<String> = tags
            .iter()
            .filter_map(Value::as_str)
            .map(str::to_owned)
            .collect();
        store.set_note_tags(&note.id, &tags).map_err(db_error)?;
    }
    store.record_sync_change(&note.id).map_err(db_error)?;
    let note = store.get_note(&note.id).map_err(db_error)?.unwrap_or(note);
    Ok((201, to_json(&note), JSON_TYPE))
}

fn update_note(store: &Store, id: &str, body: &str) -> ApiResult {
    let existing = store
        .get_note(id)
        .map_err(db_error)?
        .ok_or((404, json!({ "error": "note not found" })))?;
    let value: Value = parse_json(body)?;
    let title = value
        .get("title")
        .and_then(Value::as_str)
        .unwrap_or(existing.title.as_str());
    let text = value
        .get("body")
        .and_then(Value::as_str)
        .unwrap_or(existing.body.as_str());
    if title != existing.title || text != existing.body {
        store.update_note(id, title, text).map_err(db_error)?;
    }
    match value.get("notebook_id") {
        None => {}
        Some(Value::Null) => {
            if existing.notebook_id.is_some() {
                store.set_note_notebook(id, None).map_err(db_error)?;
            }
        }
        Some(Value::String(notebook_id)) => {
            let notebook_id = notebook_id.trim();
            let notebook_id = if notebook_id.is_empty() {
                None
            } else {
                Some(notebook_id)
            };
            if notebook_id != existing.notebook_id.as_deref() {
                store.set_note_notebook(id, notebook_id).map_err(db_error)?;
            }
        }
        Some(_) => {
            return Err((
                400,
                json!({ "error": "notebook_id must be a string or null" }),
            ));
        }
    }
    if let Some(tags) = value.get("tags") {
        let items = tags
            .as_array()
            .ok_or((400, json!({ "error": "tags must be an array" })))?;
        let tags: Vec<String> = items
            .iter()
            .filter_map(Value::as_str)
            .map(str::to_owned)
            .collect();
        if tags != existing.tags {
            store.set_note_tags(id, &tags).map_err(db_error)?;
        }
    }
    store.record_sync_change(id).map_err(db_error)?;
    let note = store
        .get_note(id)
        .map_err(db_error)?
        .ok_or((404, json!({ "error": "note not found" })))?;
    json_ok(json!(note))
}

fn delete_note(store: &Store, id: &str) -> ApiResult {
    match store.delete_note(id).map_err(db_error)? {
        true => {
            store.record_sync_change(id).map_err(db_error)?;
            json_ok(json!({ "deleted": id }))
        }
        false => Err((404, json!({ "error": "note not found" }))),
    }
}

fn create_notebook(store: &Store, body: &str) -> ApiResult {
    let value: Value = parse_json(body)?;
    let name = value
        .get("name")
        .and_then(Value::as_str)
        .ok_or((400, json!({ "error": "missing notebook name" })))?;
    let notebook = store.create_notebook(name).map_err(|error| match error {
        zephyr_core::Error::InvalidInput(message) => (400, json!({ "error": message })),
        other => db_error(other),
    })?;
    Ok((201, to_json(&notebook), JSON_TYPE))
}

fn delete_notebook(store: &Store, id: &str) -> ApiResult {
    let affected = store
        .query_notes(&NoteFilter {
            notebook_id: Some(id.to_owned()),
            ..Default::default()
        })
        .map_err(db_error)?;
    match store.delete_notebook(id).map_err(db_error)? {
        true => {
            for note in affected {
                store.record_sync_change(&note.id).map_err(db_error)?;
            }
            json_ok(json!({ "deleted": id }))
        }
        false => Err((404, json!({ "error": "notebook not found" }))),
    }
}

fn parse_json<T: serde::de::DeserializeOwned>(body: &str) -> Result<T, (u16, Value)> {
    serde_json::from_str(body).map_err(|error| {
        (
            400,
            json!({ "error": format!("invalid JSON body: {error}") }),
        )
    })
}

fn db_error(error: zephyr_core::Error) -> (u16, Value) {
    (500, json!({ "error": error.to_string() }))
}

fn json_ok(value: Value) -> ApiResult {
    Ok((200, value.to_string(), JSON_TYPE))
}

fn to_json<T: serde::Serialize>(value: &T) -> String {
    serde_json::to_string(value).unwrap_or_else(|_| "null".to_owned())
}

fn query_param(query: &str, key: &str) -> Option<String> {
    for pair in query.split('&') {
        let (name, value) = pair.split_once('=').unwrap_or((pair, ""));
        if decode_component(name) == key {
            return Some(decode_component(value));
        }
    }
    None
}

fn decode_component(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        match bytes[index] {
            b'%' if index + 2 < bytes.len() => {
                let hex = std::str::from_utf8(&bytes[index + 1..index + 3]).ok();
                match hex.and_then(|hex| u8::from_str_radix(hex, 16).ok()) {
                    Some(byte) => {
                        out.push(byte);
                        index += 3;
                    }
                    None => {
                        out.push(bytes[index]);
                        index += 1;
                    }
                }
            }
            b'+' => {
                out.push(b' ');
                index += 1;
            }
            byte => {
                out.push(byte);
                index += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn respond_text(
    request: Request,
    status: u16,
    content_type: &str,
    body: String,
) -> std::io::Result<()> {
    let header = Header::from_bytes("Content-Type", content_type)
        .map_err(|_| std::io::Error::other("invalid content type header"))?;
    let cache = Header::from_bytes("Cache-Control", "no-store")
        .map_err(|_| std::io::Error::other("invalid cache header"))?;
    request.respond(
        Response::from_string(body)
            .with_status_code(status)
            .with_header(header)
            .with_header(cache),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_query_components() {
        assert_eq!(decode_component("hello+world"), "hello world");
        assert_eq!(decode_component("a%2Fb%20c"), "a/b c");
        assert_eq!(
            query_param("q=hello+world&tag=work", "tag").as_deref(),
            Some("work")
        );
        assert_eq!(
            query_param("q=hello%20world", "q").as_deref(),
            Some("hello world")
        );
        assert_eq!(query_param("q=x", "missing"), None);
    }

    #[test]
    fn sync_endpoint_merges_and_returns_changes() {
        let store = Store::open_in_memory().unwrap();
        let outgoing = json!({
            "cursor": 0,
            "changes": [{
                "id": "note-1",
                "title": "Pi note",
                "body": "synced",
                "created_at": 10,
                "updated_at": 10,
                "version": 1,
                "deleted_at": null,
                "notebook": "Work",
                "tags": ["sync"]
            }]
        });
        let (status, body, _) = sync_endpoint(&store, &outgoing.to_string()).unwrap();
        assert_eq!(status, 200);
        let value: Value = serde_json::from_str(&body).unwrap();
        assert_eq!(value["resolutions"].as_array().unwrap().len(), 1);
        assert_eq!(value["changes"].as_array().unwrap().len(), 1);
        assert!(value["cursor"].as_i64().unwrap() > 0);

        let saved = store.get_note("note-1").unwrap().unwrap();
        assert_eq!(saved.title, "Pi note");
        assert_eq!(saved.tags, vec!["sync".to_owned()]);
        let notebooks = store.list_notebooks().unwrap();
        assert_eq!(notebooks.len(), 1);
        assert_eq!(notebooks[0].name, "Work");
    }

    #[test]
    fn crud_routes_update_and_log_notes() {
        let store = Store::open_in_memory().unwrap();
        let (status, body, _) = route(
            &store,
            "POST",
            "/api/notes",
            "",
            r#"{"title":"Web","body":"hello","tags":["web"]}"#,
        )
        .unwrap();
        assert_eq!(status, 201);
        let note: Value = serde_json::from_str(&body).unwrap();
        let id = note["id"].as_str().unwrap().to_owned();
        let (_, changes) = store.sync_changes_since(0).unwrap();
        assert_eq!(changes.len(), 1);

        let (status, body, _) = route(
            &store,
            "PATCH",
            &format!("/api/notes/{id}"),
            "",
            r#"{"title":"Web 2","body":"edited"}"#,
        )
        .unwrap();
        assert_eq!(status, 200);
        let note: Value = serde_json::from_str(&body).unwrap();
        assert_eq!(note["title"], "Web 2");
        assert_eq!(store.sync_changes_since(0).unwrap().1.len(), 2);

        let (status, _, _) = route(&store, "DELETE", &format!("/api/notes/{id}"), "", "").unwrap();
        assert_eq!(status, 200);
        assert!(store.get_note(&id).unwrap().is_none());
        assert!(store.sync_note(&id).unwrap().unwrap().deleted_at.is_some());
    }
}
