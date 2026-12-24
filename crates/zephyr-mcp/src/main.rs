use std::io::{self, BufRead, Write};

use anyhow::Context as _;
use serde_json::{Value, json};
use zephyr_core::{Error, Note, NoteFilter, Store, default_db_path};

const SUPPORTED_PROTOCOL_VERSIONS: &[&str] = &["2025-06-18", "2025-03-26", "2024-11-05"];
const LATEST_PROTOCOL_VERSION: &str = "2025-06-18";

type ToolResult = Result<Value, (i64, String)>;

fn main() -> anyhow::Result<()> {
    let path = default_db_path();
    let store = Store::open(&path)
        .with_context(|| format!("failed to open notes database at {}", path.display()))?;
    let stdin = io::stdin();
    let stdout = io::stdout();
    serve(&store, stdin.lock(), stdout.lock()).context("mcp server stopped")
}

fn serve(store: &Store, input: impl BufRead, mut output: impl Write) -> io::Result<()> {
    for line in input.lines() {
        let line = line?;
        if line.trim().is_empty() {
            continue;
        }
        let response = match serde_json::from_str::<Value>(&line) {
            Ok(request) => handle_request(store, &request),
            Err(error) => Some(error_response(
                Value::Null,
                -32700,
                format!("parse error: {error}"),
            )),
        };
        if let Some(response) = response {
            serde_json::to_writer(&mut output, &response)?;
            output.write_all(b"\n")?;
            output.flush()?;
        }
    }
    Ok(())
}

fn handle_request(store: &Store, request: &Value) -> Option<Value> {
    let id = request.get("id").cloned();
    let Some(method) = request.get("method").and_then(Value::as_str) else {
        return id.map(|id| error_response(id, -32600, "invalid request: missing method".into()));
    };
    let params = request.get("params").cloned().unwrap_or(Value::Null);

    // Notifications have no id and expect no response.
    let id = id?;

    match method {
        "initialize" => Some(ok_response(id, initialize(&params))),
        "ping" => Some(ok_response(id, json!({}))),
        "tools/list" => Some(ok_response(id, json!({ "tools": tools() }))),
        "tools/call" => Some(match call_tool(store, &params) {
            Ok(result) => ok_response(id, result),
            Err((code, message)) => error_response(id, code, message),
        }),
        other => Some(error_response(
            id,
            -32601,
            format!("method not found: {other}"),
        )),
    }
}

fn initialize(params: &Value) -> Value {
    let requested = params.get("protocolVersion").and_then(Value::as_str);
    let protocol_version = requested
        .filter(|version| SUPPORTED_PROTOCOL_VERSIONS.contains(version))
        .unwrap_or(LATEST_PROTOCOL_VERSION);

    json!({
        "protocolVersion": protocol_version,
        "capabilities": { "tools": { "listChanged": false } },
        "serverInfo": {
            "name": "zephyr-mcp",
            "version": env!("CARGO_PKG_VERSION")
        },
        "instructions": "Tools for the user's local Zephyr notes. Changes are saved immediately and appear in the Zephyr desktop app."
    })
}

fn tools() -> Vec<Value> {
    vec![
        json!({
            "name": "list_notes",
            "description": "List notes ordered by most recently updated. Supports search, notebook and tag filters.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "query": { "type": "string", "description": "Optional search query. All words must match." },
                    "notebook": { "type": "string", "description": "Optional notebook name." },
                    "tag": { "type": "string", "description": "Optional tag name." }
                }
            }
        }),
        json!({
            "name": "search_notes",
            "description": "Search notes by title and body using full-text search. Returns matching notes with a short preview.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "query": { "type": "string", "description": "Search query. All words must match." },
                    "notebook": { "type": "string", "description": "Optional notebook name." },
                    "tag": { "type": "string", "description": "Optional tag name." }
                },
                "required": ["query"]
            }
        }),
        json!({
            "name": "get_note",
            "description": "Fetch a single note including its full body, notebook and tags.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "id": { "type": "string", "description": "The note id." }
                },
                "required": ["id"]
            }
        }),
        json!({
            "name": "create_note",
            "description": "Create a new note and return it. The notebook is created if it does not exist.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "title": { "type": "string", "description": "Note title." },
                    "body": { "type": "string", "description": "Note body (markdown/plain text)." },
                    "notebook": { "type": "string", "description": "Notebook name; created if missing." },
                    "tags": {
                        "type": "array",
                        "items": { "type": "string" },
                        "description": "Tag names for the note."
                    }
                }
            }
        }),
        json!({
            "name": "update_note",
            "description": "Update a note's title, body, notebook or tags. Omitted fields are left unchanged.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "id": { "type": "string", "description": "The note id." },
                    "title": { "type": "string", "description": "Replacement title." },
                    "body": { "type": "string", "description": "Replacement body (markdown/plain text)." },
                    "notebook": { "type": ["string", "null"], "description": "Notebook name (created if missing), empty string or null to remove from a notebook." },
                    "tags": {
                        "type": ["array", "null"],
                        "items": { "type": "string" },
                        "description": "Replacement tag list; empty array or null clears tags."
                    }
                },
                "required": ["id"]
            }
        }),
        json!({
            "name": "delete_note",
            "description": "Delete a note permanently.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "id": { "type": "string", "description": "The note id." }
                },
                "required": ["id"]
            }
        }),
        json!({
            "name": "list_notebooks",
            "description": "List notebooks with their note counts.",
            "inputSchema": { "type": "object", "properties": {} }
        }),
        json!({
            "name": "create_notebook",
            "description": "Create a notebook (or return the existing notebook with the same name, case-insensitive).",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "name": { "type": "string", "description": "Notebook name." }
                },
                "required": ["name"]
            }
        }),
        json!({
            "name": "delete_notebook",
            "description": "Delete a notebook. Notes in it are kept and become unfiled.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "id": { "type": "string", "description": "The notebook id." }
                },
                "required": ["id"]
            }
        }),
        json!({
            "name": "list_tags",
            "description": "List tags with their note counts.",
            "inputSchema": { "type": "object", "properties": {} }
        }),
    ]
}

fn call_tool(store: &Store, params: &Value) -> ToolResult {
    let name = params
        .get("name")
        .and_then(Value::as_str)
        .ok_or((-32602, "invalid params: missing tool name".to_owned()))?;
    let arguments = params
        .get("arguments")
        .cloned()
        .unwrap_or_else(|| json!({}));

    match name {
        "list_notes" | "search_notes" => {
            let require_query = name == "search_notes";
            let query = if require_query {
                Some(required_str(&arguments, "query")?.to_owned())
            } else {
                optional_str(&arguments, "query")?.map(str::to_owned)
            };
            let mut filter = NoteFilter {
                query,
                tag: optional_str(&arguments, "tag")?.map(str::to_owned),
                ..Default::default()
            };
            if let Some(notebook) =
                optional_str(&arguments, "notebook")?.filter(|n| !n.trim().is_empty())
            {
                match store.find_notebook(notebook).map_err(internal)? {
                    Some(notebook) => filter.notebook_id = Some(notebook.id),
                    None => return Ok(tool_text(&json!([]))),
                }
            }
            let notes = store.query_notes(&filter).map_err(internal)?;
            Ok(tool_text(&json!(notes)))
        }
        "get_note" => {
            let id = required_str(&arguments, "id")?;
            match store.get_note(id).map_err(internal)? {
                Some(note) => Ok(tool_text(&json!(note))),
                None => Ok(tool_error(format!("note not found: {id}"))),
            }
        }
        "create_note" => {
            let title = optional_str(&arguments, "title")?.unwrap_or("");
            let body = optional_str(&arguments, "body")?.unwrap_or("");
            let notebook = optional_str(&arguments, "notebook")?
                .map(str::trim)
                .filter(|name| !name.is_empty())
                .map(str::to_owned);
            let tags = optional_tags(&arguments, "tags")?;
            let note = store.create_note(title, body).map_err(internal)?;
            if let Some(notebook) = notebook {
                let notebook = store.create_notebook(&notebook).map_err(internal)?;
                store
                    .set_note_notebook(&note.id, Some(&notebook.id))
                    .map_err(internal)?;
            }
            if let Some(tags) = tags {
                store.set_note_tags(&note.id, &tags).map_err(internal)?;
            }
            let note = store.get_note(&note.id).map_err(internal)?.unwrap_or(note);
            Ok(tool_text(&json!(note)))
        }
        "update_note" => {
            let id = required_str(&arguments, "id")?;
            let title = optional_str(&arguments, "title")?;
            let body = optional_str(&arguments, "body")?;
            let notebook = notebook_update(&arguments)?;
            let tags = optional_tags(&arguments, "tags")?;
            let Some(existing) = store.get_note(id).map_err(internal)? else {
                return Ok(tool_error(format!("note not found: {id}")));
            };
            store
                .update_note(
                    id,
                    title.unwrap_or(existing.title.as_str()),
                    body.unwrap_or(existing.body.as_str()),
                )
                .map_err(internal)?;
            if let Some(notebook) = notebook {
                let notebook_id = match notebook.filter(|name| !name.trim().is_empty()) {
                    Some(name) => Some(store.create_notebook(&name).map_err(internal)?.id),
                    None => None,
                };
                store
                    .set_note_notebook(id, notebook_id.as_deref())
                    .map_err(internal)?;
            }
            if let Some(tags) = tags {
                store.set_note_tags(id, &tags).map_err(internal)?;
            }
            let note: Note = store
                .get_note(id)
                .map_err(internal)?
                .ok_or_else(|| internal(Error::NotFound(id.to_owned())))?;
            Ok(tool_text(&json!(note)))
        }
        "delete_note" => {
            let id = required_str(&arguments, "id")?;
            match store.delete_note(id).map_err(internal)? {
                true => Ok(tool_text(&json!({ "deleted": id }))),
                false => Ok(tool_error(format!("note not found: {id}"))),
            }
        }
        "list_notebooks" => {
            let notebooks = store.list_notebooks().map_err(internal)?;
            Ok(tool_text(&json!(notebooks)))
        }
        "create_notebook" => {
            let name = required_str(&arguments, "name")?;
            let notebook = store.create_notebook(name).map_err(|error| match error {
                Error::InvalidInput(message) => (-32602, message),
                other => internal(other),
            })?;
            Ok(tool_text(&json!(notebook)))
        }
        "delete_notebook" => {
            let id = required_str(&arguments, "id")?;
            match store.delete_notebook(id).map_err(internal)? {
                true => Ok(tool_text(&json!({ "deleted": id }))),
                false => Ok(tool_error(format!("notebook not found: {id}"))),
            }
        }
        "list_tags" => {
            let tags = store.list_tags().map_err(internal)?;
            Ok(tool_text(&json!(tags)))
        }
        other => Err((-32602, format!("unknown tool: {other}"))),
    }
}

/// Returns `Ok(None)` when the field is absent, `Ok(Some(None))` when it is
/// explicitly cleared (null or empty string), and `Ok(Some(Some(name)))`
/// otherwise.
fn notebook_update(arguments: &Value) -> Result<Option<Option<String>>, (i64, String)> {
    match arguments.get("notebook") {
        None => Ok(None),
        Some(Value::Null) => Ok(Some(None)),
        Some(Value::String(name)) => {
            let name = name.trim();
            if name.is_empty() {
                Ok(Some(None))
            } else {
                Ok(Some(Some(name.to_owned())))
            }
        }
        Some(_) => Err((-32602, "argument \"notebook\" must be a string".into())),
    }
}

fn optional_tags(arguments: &Value, key: &str) -> Result<Option<Vec<String>>, (i64, String)> {
    match arguments.get(key) {
        None => Ok(None),
        Some(Value::Null) => Ok(Some(Vec::new())),
        Some(Value::Array(items)) => items
            .iter()
            .map(|item| {
                item.as_str().map(str::to_owned).ok_or((
                    -32602,
                    format!("argument {key:?} must be an array of strings"),
                ))
            })
            .collect::<Result<Vec<_>, _>>()
            .map(Some),
        Some(_) => Err((
            -32602,
            format!("argument {key:?} must be an array of strings"),
        )),
    }
}

fn optional_str<'a>(arguments: &'a Value, key: &str) -> Result<Option<&'a str>, (i64, String)> {
    match arguments.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(value)) => Ok(Some(value)),
        Some(_) => Err((-32602, format!("argument {key:?} must be a string"))),
    }
}

fn required_str<'a>(arguments: &'a Value, key: &str) -> Result<&'a str, (i64, String)> {
    optional_str(arguments, key)?.ok_or((-32602, format!("missing required argument {key:?}")))
}

fn internal(error: Error) -> (i64, String) {
    (-32603, error.to_string())
}

fn tool_text(value: &Value) -> Value {
    let text = serde_json::to_string_pretty(value).unwrap_or_else(|_| value.to_string());
    json!({
        "content": [{ "type": "text", "text": text }],
        "isError": false
    })
}

fn tool_error(message: impl Into<String>) -> Value {
    json!({
        "content": [{ "type": "text", "text": message.into() }],
        "isError": true
    })
}

fn ok_response(id: Value, result: Value) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "result": result })
}

fn error_response(id: Value, code: i64, message: String) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "error": { "code": code, "message": message } })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn call(store: &Store, request: Value) -> Value {
        handle_request(store, &request).expect("request should produce a response")
    }

    fn tool_call(store: &Store, id: i64, name: &str, arguments: Value) -> Value {
        call(
            store,
            json!({ "jsonrpc": "2.0", "id": id, "method": "tools/call", "params": { "name": name, "arguments": arguments } }),
        )
    }

    fn tool_json(response: &Value) -> Value {
        let text = response["result"]["content"][0]["text"].as_str().unwrap();
        serde_json::from_str(text).unwrap()
    }

    #[test]
    fn initialize_negotiates_protocol_version() {
        let store = Store::open_in_memory().unwrap();
        let response = call(
            &store,
            json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": { "protocolVersion": "2024-11-05" } }),
        );
        assert_eq!(response["result"]["protocolVersion"], "2024-11-05");

        let response = call(
            &store,
            json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": { "protocolVersion": "1999-01-01" } }),
        );
        assert_eq!(
            response["result"]["protocolVersion"],
            LATEST_PROTOCOL_VERSION
        );
    }

    #[test]
    fn notifications_are_ignored() {
        let store = Store::open_in_memory().unwrap();
        let notification = json!({ "jsonrpc": "2.0", "method": "notifications/initialized" });
        assert!(handle_request(&store, &notification).is_none());
    }

    #[test]
    fn tools_roundtrip_notes() {
        let store = Store::open_in_memory().unwrap();

        let listed = call(
            &store,
            json!({ "jsonrpc": "2.0", "id": 2, "method": "tools/list" }),
        );
        let names = listed["result"]["tools"]
            .as_array()
            .unwrap()
            .iter()
            .map(|tool| tool["name"].as_str().unwrap())
            .collect::<Vec<_>>();
        assert_eq!(
            names,
            vec![
                "list_notes",
                "search_notes",
                "get_note",
                "create_note",
                "update_note",
                "delete_note",
                "list_notebooks",
                "create_notebook",
                "delete_notebook",
                "list_tags"
            ]
        );

        let created = tool_call(
            &store,
            3,
            "create_note",
            json!({ "title": "Trip", "body": "pack a kite" }),
        );
        assert_eq!(created["result"]["isError"], false);
        let note = tool_json(&created);
        let id = note["id"].as_str().unwrap().to_owned();

        let found = tool_call(&store, 4, "search_notes", json!({ "query": "kite" }));
        let hits = tool_json(&found);
        assert_eq!(hits.as_array().unwrap().len(), 1);
        assert_eq!(hits[0]["id"], id);

        let updated = tool_call(
            &store,
            5,
            "update_note",
            json!({ "id": id, "body": "pack a kite and a sandwich" }),
        );
        let note = tool_json(&updated);
        assert_eq!(note["title"], "Trip");
        assert_eq!(note["body"], "pack a kite and a sandwich");

        let deleted = tool_call(&store, 6, "delete_note", json!({ "id": id }));
        assert_eq!(deleted["result"]["isError"], false);

        let missing = tool_call(&store, 7, "get_note", json!({ "id": id }));
        assert_eq!(missing["result"]["isError"], true);
    }

    #[test]
    fn notebooks_and_tags_tools() {
        let store = Store::open_in_memory().unwrap();

        let created = tool_call(
            &store,
            1,
            "create_note",
            json!({
                "title": "Recipe",
                "body": "pasta with basil",
                "notebook": "Kitchen",
                "tags": ["food", "quick"]
            }),
        );
        assert_eq!(created["result"]["isError"], false);
        let note = tool_json(&created);
        let id = note["id"].as_str().unwrap().to_owned();
        assert_eq!(note["tags"], json!(["food", "quick"]));
        assert!(note["notebook_id"].is_string());

        let notebooks = tool_json(&tool_call(&store, 2, "list_notebooks", json!({})));
        assert_eq!(notebooks.as_array().unwrap().len(), 1);
        assert_eq!(notebooks[0]["name"], "Kitchen");
        assert_eq!(notebooks[0]["note_count"], 1);
        let notebook_id = notebooks[0]["id"].as_str().unwrap().to_owned();

        let tags = tool_json(&tool_call(&store, 3, "list_tags", json!({})));
        let tag_names = tags
            .as_array()
            .unwrap()
            .iter()
            .map(|tag| tag["name"].as_str().unwrap())
            .collect::<Vec<_>>();
        assert_eq!(tag_names, vec!["food", "quick"]);

        let by_filter = tool_json(&tool_call(
            &store,
            4,
            "list_notes",
            json!({ "notebook": "kitchen", "tag": "food", "query": "basil" }),
        ));
        assert_eq!(by_filter.as_array().unwrap().len(), 1);
        let none = tool_json(&tool_call(
            &store,
            5,
            "list_notes",
            json!({ "notebook": "missing" }),
        ));
        assert!(none.as_array().unwrap().is_empty());

        let updated = tool_json(&tool_call(
            &store,
            6,
            "update_note",
            json!({ "id": id, "notebook": null, "tags": ["savory"] }),
        ));
        assert_eq!(updated["notebook_id"], Value::Null);
        assert_eq!(updated["tags"], json!(["savory"]));

        let deleted = tool_call(&store, 7, "delete_notebook", json!({ "id": notebook_id }));
        assert_eq!(deleted["result"]["isError"], false);
        let missing = tool_call(&store, 8, "delete_notebook", json!({ "id": notebook_id }));
        assert_eq!(missing["result"]["isError"], true);
    }

    #[test]
    fn stdio_framing_reads_requests_and_writes_responses() {
        let store = Store::open_in_memory().unwrap();
        let input = concat!(
            "{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"ping\"}\n",
            "{\"jsonrpc\":\"2.0\",\"method\":\"notifications/initialized\"}\n",
            "not json\n"
        );
        let mut output = Vec::new();
        serve(&store, input.as_bytes(), &mut output).unwrap();
        let lines = String::from_utf8(output).unwrap();
        let lines = lines.lines().collect::<Vec<_>>();
        assert_eq!(lines.len(), 2);
        assert!(lines[0].contains("\"id\":1"));
        assert!(lines[1].contains("-32700"));
    }
}
