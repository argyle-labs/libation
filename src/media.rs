use plugin_toolkit::anyhow::{anyhow, bail, Result};
use plugin_toolkit::contract::config::OrcaEnv;
use plugin_toolkit::instances::{instances, InstanceConfig};
use plugin_toolkit::media::{MediaBackend, MediaCapability, MediaError, MediaItem, MediaType};
use plugin_toolkit::serde_json::Value;
use plugin_toolkit::tool_manifest::minimal_ctx;
use serde::Deserialize;

#[derive(Debug, Clone, Deserialize, schemars::JsonSchema)]
pub struct LibationInstance {
    pub export_path: String,
}

impl InstanceConfig for LibationInstance {
    const PLUGIN: &'static str = "libation";
}

fn export_path() -> Result<String> {
    let mut ctx = minimal_ctx(OrcaEnv::default());
    ctx.set_plugin_principal(LibationInstance::PLUGIN);
    instances::<LibationInstance>(&ctx)?
        .into_iter()
        .filter(|i| i.enabled)
        .min_by(|a, b| a.name.cmp(&b.name))
        .map(|i| i.config.export_path)
        .ok_or_else(|| anyhow!("no enabled libation instance"))
}

pub struct LibationMedia;

#[plugin_toolkit::prelude::orca::seam]
impl MediaBackend for LibationMedia {
    fn name(&self) -> &str {
        "libation"
    }
    fn media_type(&self) -> MediaType {
        MediaType::Audiobooks
    }
    fn capabilities(&self) -> Vec<MediaCapability> {
        vec![MediaCapability::DownloadedBy, MediaCapability::List]
    }
    fn endpoint(&self) -> String {
        String::new()
    }
    async fn list(&self) -> Result<Vec<MediaItem>, MediaError> {
        export_path()
            .and_then(|p| load(&p))
            .map_err(|e| MediaError::Other(format!("{e:#}")))
    }
}

fn text(v: &Value, key: &str) -> String {
    match v.get(key) {
        Some(Value::String(s)) => s.clone(),
        Some(Value::Null) | None => String::new(),
        Some(other) => other.to_string(),
    }
}

pub fn parse_export(json: &str) -> Result<Vec<MediaItem>> {
    let root: Value = plugin_toolkit::serde_json::from_str(json)
        .map_err(|_| anyhow!("not a Libation JSON export"))?;
    let rows = root
        .as_array()
        .ok_or_else(|| anyhow!("not a Libation JSON export"))?;
    if rows.len() > MAX_ROWS {
        bail!("Libation export exceeds {MAX_ROWS} rows");
    }
    Ok(rows
        .iter()
        .map(|r| MediaItem {
            id: text(r, "AudibleProductId"),
            title: text(r, "Title"),
            status: Some(text(r, "BookStatus")),
            path: None,
        })
        .collect())
}

const MAX_EXPORT_BYTES: u64 = 64 * 1024 * 1024;
const MAX_ROWS: usize = 100_000;

fn read_export(file: &str) -> Option<String> {
    use std::io::Read;
    let path = std::fs::canonicalize(file).ok()?;
    if path.extension()? != "json" {
        return None;
    }
    let f = std::fs::File::open(&path).ok()?;
    let meta = f.metadata().ok()?;
    if !meta.is_file() || meta.len() > MAX_EXPORT_BYTES {
        return None;
    }
    let mut body = String::new();
    f.take(MAX_EXPORT_BYTES + 1)
        .read_to_string(&mut body)
        .ok()?;
    (body.len() as u64 <= MAX_EXPORT_BYTES).then_some(body)
}

fn load(file: &str) -> Result<Vec<MediaItem>> {
    let body = read_export(file).ok_or_else(|| anyhow!("not a readable Libation JSON export"))?;
    parse_export(&body).map_err(|_| anyhow!("not a readable Libation JSON export"))
}

#[cfg(test)]
mod tests {
    use super::*;

    const EXPORT: &str = r#"[
        {"AudibleProductId":"B01","Title":"We Are Legion","AuthorNames":"Dennis E. Taylor","NarratorNames":"Ray Porter","SeriesNames":"Bobiverse","SeriesOrder":"1","BookStatus":"Liberated","DatePublished":"2016-09-20T00:00:00","LengthInMinutes":580},
        {"AudibleProductId":"B02","Title":"For We Are Many","AuthorNames":"Dennis E. Taylor","SeriesNames":"Bobiverse","SeriesOrder":2,"BookStatus":"NotLiberated","DatePublished":null},
        {"AudibleProductId":"B03","Title":"Broken","BookStatus":"Error"}
    ]"#;

    #[test]
    fn parses_export_rows() {
        let books = parse_export(EXPORT).unwrap();
        assert_eq!(books.len(), 3);
        assert_eq!(books[0].id, "B01");
        assert_eq!(books[1].status.as_deref(), Some("NotLiberated"));
        assert_eq!(books[2].title, "Broken");
    }

    #[test]
    fn rejects_non_export_without_echoing_content() {
        let err = parse_export("{\"secret\":\"hunter2\"}")
            .unwrap_err()
            .to_string();
        assert!(!err.contains("hunter2"));
        assert!(load("/etc/passwd").is_err());
    }

    #[test]
    fn load_rejects_symlink_to_non_json_and_dirs() {
        let dir = std::env::temp_dir().join(format!("libation-test-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("d.json")).unwrap();
        let target = dir.join("secret.txt");
        std::fs::write(&target, "[]").unwrap();
        let link = dir.join("link.json");
        std::fs::remove_file(&link).ok();
        std::os::unix::fs::symlink(&target, &link).unwrap();
        let ok = dir.join("ok.json");
        std::fs::write(&ok, EXPORT).unwrap();
        let e1 = load(link.to_str().unwrap()).unwrap_err().to_string();
        let e2 = load(dir.join("d.json").to_str().unwrap())
            .unwrap_err()
            .to_string();
        let e3 = load(dir.join("missing.json").to_str().unwrap())
            .unwrap_err()
            .to_string();
        assert_eq!(e1, e2);
        assert_eq!(e2, e3);
        assert_eq!(load(ok.to_str().unwrap()).unwrap().len(), 3);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn rejects_export_over_row_cap() {
        let body = format!("[{}{{}}]", "{},".repeat(MAX_ROWS));
        assert!(parse_export(&body).is_err());
        let body = format!("[{}{{}}]", "{},".repeat(MAX_ROWS - 1));
        assert_eq!(parse_export(&body).unwrap().len(), MAX_ROWS);
    }

}
