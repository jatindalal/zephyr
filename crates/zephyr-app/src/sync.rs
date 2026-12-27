use std::path::Path;
use std::time::Duration;

use anyhow::Context as _;
use serde::Deserialize;
use serde_json::json;
use zephyr_core::{Store, SyncNote};

#[derive(Debug, Clone, Default)]
pub struct SyncReport {
    pub applied: usize,
}

#[derive(Deserialize)]
struct SyncResponse {
    cursor: i64,
    #[serde(default)]
    changes: Vec<SyncNote>,
    #[serde(default)]
    resolutions: Vec<SyncNote>,
}

pub fn normalize_server_url(raw: &str) -> String {
    let raw = raw.trim();
    if raw.is_empty() {
        return String::new();
    }
    let (scheme, rest) = if let Some(rest) = raw.strip_prefix("http://") {
        ("http://", rest)
    } else if let Some(rest) = raw.strip_prefix("https://") {
        ("https://", rest)
    } else {
        ("http://", raw)
    };
    let (authority, path) = match rest.find('/') {
        Some(index) => (&rest[..index], &rest[index..]),
        None => (rest, ""),
    };
    let authority = authority.trim();
    if authority.is_empty() {
        return String::new();
    }
    let has_port = if authority.starts_with('[') {
        authority.contains("]:")
    } else {
        authority.contains(':')
    };
    let authority = if has_port || scheme == "https://" {
        authority.to_owned()
    } else {
        format!("{authority}:8787")
    };
    format!("{scheme}{authority}{path}")
}

pub fn sync_once(db_path: &Path, server_url: &str) -> anyhow::Result<SyncReport> {
    let server_url = normalize_server_url(server_url);
    if server_url.is_empty() {
        anyhow::bail!("no sync server configured");
    }
    let store = Store::open(db_path).context("could not open notes database for sync")?;
    let cursor = store.sync_cursor().context("could not read sync cursor")?;
    let outgoing = store
        .dirty_sync_notes()
        .context("could not read pending changes")?;
    let url = format!("{}/api/sync", server_url.trim_end_matches('/'));
    let response = ureq::post(&url)
        .timeout(Duration::from_secs(5))
        .send_json(json!({ "cursor": cursor, "changes": outgoing }))
        .map_err(|error| anyhow::anyhow!("{error}"))?;
    let response: SyncResponse = response
        .into_json()
        .context("invalid sync response from server")?;
    let mut applied = 0;
    for note in response.changes.iter().chain(response.resolutions.iter()) {
        if store
            .apply_sync_note(note)
            .context("could not apply remote note")?
        {
            applied += 1;
        }
    }
    store
        .set_sync_cursor(response.cursor)
        .context("could not save sync cursor")?;
    let _ = outgoing.len();
    Ok(SyncReport { applied })
}

#[cfg(test)]
mod tests {
    use super::normalize_server_url;

    #[test]
    fn normalizes_server_addresses() {
        assert_eq!(normalize_server_url(""), "");
        assert_eq!(normalize_server_url("   "), "");
        assert_eq!(
            normalize_server_url("192.168.1.20"),
            "http://192.168.1.20:8787"
        );
        assert_eq!(
            normalize_server_url("192.168.1.20:9000"),
            "http://192.168.1.20:9000"
        );
        assert_eq!(normalize_server_url("raspi"), "http://raspi:8787");
        assert_eq!(
            normalize_server_url("http://raspi:8787/"),
            "http://raspi:8787/"
        );
        assert_eq!(
            normalize_server_url("https://notes.example.com"),
            "https://notes.example.com"
        );
        assert_eq!(
            normalize_server_url("https://notes.example.com:8443/x"),
            "https://notes.example.com:8443/x"
        );
        assert_eq!(
            normalize_server_url(" http://10.0.0.5:8080/prefix "),
            "http://10.0.0.5:8080/prefix"
        );
        assert_eq!(normalize_server_url("[::1]"), "http://[::1]:8787");
    }
}
