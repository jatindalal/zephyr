use std::io::{self, BufRead, Write};

use anyhow::Context as _;
use serde_json::{Value, json};
use zephyr_core::{Store, default_db_path};

const SUPPORTED_PROTOCOL_VERSIONS: &[&str] = &["2025-06-18", "2025-03-26", "2024-11-05"];
const LATEST_PROTOCOL_VERSION: &str = "2025-06-18";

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
            "description": "List notes ordered by most recently updated. Pass an optional query to search titles and bodies.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "query": { "type": "string", "description": "Optional search query. All words must match." }
                }
            }
        }),
        json!({
            "name": "search_notes",
            "description": "Search notes by title and body using full-text search. Returns matching notes with a short preview.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "query": { "type": "string", "description": "Search query. All words must match." }
                },
                "required": ["query"]
            }
        }),
        json!({
            "name": "get_note",
            "description": "Fetch a single note including its full body.",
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
            "description": "Create a new note and return it.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "title": { "type": "string", "description": "Note title." },
                    "body": { "type": "string", "description": "Note body (plain text)." }
                }
            }
        }),
        json!({
            "name": "update_note",
            "description": "Update a note's title and/or body. Omitted fields are left unchanged.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "id": { "type": "string", "description": "The note id." },
                    "title": { "type": "string", "description": "Replacement title." },
                    "body": { "type": "string", "description": "Replacement body (plain text)." }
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
    ]
}

fn call_tool(store: &Store, params: &Value) -> Result<Value, (i64, String)> {
    let name = params
        .get("name")
        .and_then(Value::as_str)
        .ok_or((-32602, "invalid params: missing tool name".to_owned()))?;
    let arguments = params
        .get("arguments")
        .cloned()
        .unwrap_or_else(|| json!({}));

    let result = match name {
        "list_notes" => {
            let query = optional_str(&arguments, "query")?;
            let notes = match query.filter(|query| !query.trim().is_empty()) {
                Some(query) => store.search_notes(query),
                None => store.list_notes(),
            };
            notes.map(|notes| tool_text(&json!(notes)))
        }
        "search_notes" => {
            let query = required_str(&arguments, "query")?;
            store
                .search_notes(query)
                .map(|notes| tool_text(&json!(notes)))
        }
        "get_note" => {
            let id = required_str(&arguments, "id")?;
            store.get_note(id).map(|note| match note {
                Some(note) => tool_text(&json!(note)),
                None => tool_error(format!("note not found: {id}")),
            })
        }
        "create_note" => {
            let title = optional_str(&arguments, "title")?.unwrap_or("");
            let body = optional_str(&arguments, "body")?.unwrap_or("");
            store
                .create_note(title, body)
                .map(|note| tool_text(&json!(note)))
        }
        "update_note" => {
            let id = required_str(&arguments, "id")?;
            let title = optional_str(&arguments, "title")?;
            let body = optional_str(&arguments, "body")?;
            match store.get_note(id) {
                Ok(Some(note)) => store
                    .update_note(
                        id,
                        title.unwrap_or(note.title.as_str()),
                        body.unwrap_or(note.body.as_str()),
                    )
                    .map(|note| tool_text(&json!(note))),
                Ok(None) => Ok(tool_error(format!("note not found: {id}"))),
                Err(error) => Err(error),
            }
        }
        "delete_note" => {
            let id = required_str(&arguments, "id")?;
            match store.delete_note(id) {
                Ok(true) => Ok(tool_text(&json!({ "deleted": id }))),
                Ok(false) => Ok(tool_error(format!("note not found: {id}"))),
                Err(error) => Err(error),
            }
        }
        other => return Err((-32602, format!("unknown tool: {other}"))),
    };

    result.map_err(|error| (-32603, error.to_string()))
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
                "delete_note"
            ]
        );

        let created = call(
            &store,
            json!({ "jsonrpc": "2.0", "id": 3, "method": "tools/call", "params": { "name": "create_note", "arguments": { "title": "Trip", "body": "pack a kite" } } }),
        );
        assert_eq!(created["result"]["isError"], false);
        let text = created["result"]["content"][0]["text"].as_str().unwrap();
        let note: Value = serde_json::from_str(text).unwrap();
        let id = note["id"].as_str().unwrap().to_owned();

        let found = call(
            &store,
            json!({ "jsonrpc": "2.0", "id": 4, "method": "tools/call", "params": { "name": "search_notes", "arguments": { "query": "kite" } } }),
        );
        let text = found["result"]["content"][0]["text"].as_str().unwrap();
        let hits: Value = serde_json::from_str(text).unwrap();
        assert_eq!(hits.as_array().unwrap().len(), 1);
        assert_eq!(hits[0]["id"], id);

        let updated = call(
            &store,
            json!({ "jsonrpc": "2.0", "id": 5, "method": "tools/call", "params": { "name": "update_note", "arguments": { "id": id, "body": "pack a kite and a sandwich" } } }),
        );
        let text = updated["result"]["content"][0]["text"].as_str().unwrap();
        let note: Value = serde_json::from_str(text).unwrap();
        assert_eq!(note["title"], "Trip");
        assert_eq!(note["body"], "pack a kite and a sandwich");

        let deleted = call(
            &store,
            json!({ "jsonrpc": "2.0", "id": 6, "method": "tools/call", "params": { "name": "delete_note", "arguments": { "id": id } } }),
        );
        assert_eq!(deleted["result"]["isError"], false);

        let missing = call(
            &store,
            json!({ "jsonrpc": "2.0", "id": 7, "method": "tools/call", "params": { "name": "get_note", "arguments": { "id": id } } }),
        );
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
