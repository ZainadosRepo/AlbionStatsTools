//! Atomic JSON persistence in the user's application config directory.
//! Writes to `.json.tmp` then renames, and moves corrupted files aside to `.json.bad`.

use serde::de::DeserializeOwned;
use serde::Serialize;
use serde_json::Value;
use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

/// Caps what the webview may write; our own history and catalog are not limited.
const MAX_SETTINGS_BYTES: usize = 1 << 20;

#[derive(Debug, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct LoadedSettings {
    pub settings: Value,
    pub warning: Option<String>,
}

pub fn load(path: &Path) -> Result<LoadedSettings, String> {
    let text = match fs::read_to_string(path) {
        Ok(text) => text,
        Err(e) if e.kind() == ErrorKind::NotFound => {
            return Ok(LoadedSettings {
                settings: Value::Null,
                warning: None,
            })
        }
        Err(e) => return Err(format!("{}: {e}", path.display())),
    };
    match serde_json::from_str(&text) {
        Ok(settings) => Ok(LoadedSettings {
            settings,
            warning: None,
        }),
        Err(e) => {
            let backup = set_aside(path)
                .map_err(|r| format!("{}: {e}, sauvegarde impossible : {r}", path.display()))?;
            let warning = format!(
                "réglages illisibles ({e}), copie conservée dans {}",
                backup.display()
            );
            Ok(LoadedSettings {
                settings: Value::Null,
                warning: Some(warning),
            })
        }
    }
}

/// A data file that exists but could not be loaded.
#[derive(Debug)]
pub struct Unreadable {
    pub reason: String,
    /// Where the file was moved. `None` means it is still in place and must not be overwritten.
    pub backup: Option<PathBuf>,
}

/// Loads data written by [`save_data`]; a file that does not parse is moved aside.
pub fn load_data<T: DeserializeOwned>(path: &Path) -> Result<Option<T>, Unreadable> {
    let bytes = match fs::read(path) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(None),
        Err(e) => {
            return Err(Unreadable {
                reason: e.to_string(),
                backup: None,
            })
        }
    };
    serde_json::from_slice(&bytes)
        .map(Some)
        .map_err(|e| match set_aside(path) {
            Ok(backup) => Unreadable {
                reason: e.to_string(),
                backup: Some(backup),
            },
            Err(r) => Unreadable {
                reason: format!("{e}, mise de côté impossible : {r}"),
                backup: None,
            },
        })
}

/// Renames a corrupt file to `.json.bad`, or `.json.bad2`… so an earlier copy is never lost.
fn set_aside(path: &Path) -> std::io::Result<PathBuf> {
    let mut backup = path.with_extension("json.bad");
    let mut copy = 2;
    while backup.try_exists()? {
        backup = path.with_extension(format!("json.bad{copy}"));
        copy += 1;
    }
    fs::rename(path, &backup)?;
    Ok(backup)
}

pub fn save(path: &Path, settings: &Value) -> Result<(), String> {
    if !settings.is_object() {
        return Err("les réglages doivent être un objet JSON".into());
    }
    let text = serde_json::to_string_pretty(settings).map_err(|e| e.to_string())?;
    if text.len() > MAX_SETTINGS_BYTES {
        return Err(format!("réglages trop volumineux ({} octets)", text.len()));
    }
    write_atomic(path, text.as_bytes())
}

/// Compact, uncapped write for data the app produces itself.
pub fn save_data<T: Serialize>(path: &Path, data: &T) -> Result<(), String> {
    let bytes = serde_json::to_vec(data).map_err(|e| e.to_string())?;
    write_atomic(path, &bytes)
}

fn write_atomic(path: &Path, bytes: &[u8]) -> Result<(), String> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    }
    let tmp = path.with_extension("json.tmp");
    fs::write(&tmp, bytes).map_err(|e| format!("{}: {e}", tmp.display()))?;
    fs::rename(&tmp, path).map_err(|e| format!("{}: {e}", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn temp(name: &str) -> std::path::PathBuf {
        let dir =
            std::env::temp_dir().join(format!("albion-stats-test-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        dir.join("settings.json")
    }

    #[test]
    fn missing_file_reads_as_null() {
        let loaded = load(&temp("missing")).unwrap();
        assert_eq!((loaded.settings, loaded.warning), (Value::Null, None));
    }

    #[test]
    fn saves_then_loads_the_same_object() {
        let path = temp("roundtrip");
        let settings = json!({ "region": "europe", "compactMode": false, "meterMode": "damage" });
        save(&path, &settings).unwrap();
        assert_eq!(load(&path).unwrap().settings, settings);
    }

    #[test]
    fn moves_a_corrupt_file_aside_and_warns() {
        let path = temp("corrupt");
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, "{ invalid json").unwrap();
        let loaded = load(&path).unwrap();
        assert_eq!(loaded.settings, Value::Null);
        assert!(loaded.warning.is_some());
        assert!(!path.exists());
        assert_eq!(
            fs::read_to_string(path.with_extension("json.bad")).unwrap(),
            "{ invalid json"
        );
    }

    #[test]
    fn saves_data_larger_than_the_settings_cap() {
        let path = temp("large");
        let data = json!({ "lootLog": vec!["x".repeat(1024); 2048] });
        assert!(save(&path, &data).is_err());
        save_data(&path, &data).unwrap();
        assert!(fs::metadata(&path).unwrap().len() > MAX_SETTINGS_BYTES as u64);
        assert_eq!(load(&path).unwrap().settings, data);
    }

    #[test]
    fn round_trips_the_full_catalog() {
        use albion_core::catalog::Catalog;
        let path = temp("catalog");
        let mut catalog = Catalog::from_json_str(crate::CATALOG_JSON).unwrap();
        catalog
            .load_compact_recipes_json(crate::RECIPES_JSON, false)
            .unwrap();
        save_data(&path, &catalog.export_raw()).unwrap();
        assert!(fs::metadata(&path).unwrap().len() > MAX_SETTINGS_BYTES as u64);
        let cached = Catalog::from_json_str(&fs::read_to_string(&path).unwrap()).unwrap();
        assert_eq!(cached.item_count(), catalog.item_count());
        assert_eq!(cached.spell_count(), catalog.spell_count());
        assert_eq!(cached.recipe_count(), catalog.recipe_count());
        assert_eq!(cached.cluster_count(), catalog.cluster_count());
    }

    #[test]
    fn reports_a_write_that_cannot_happen() {
        let blocker = temp("blocked");
        save_data(&blocker, &json!({})).unwrap();
        assert!(save_data(&blocker.join("history.json"), &json!({})).is_err());
    }

    #[test]
    fn refuses_non_objects() {
        assert!(save(&temp("array"), &json!([1, 2])).is_err());
    }
}
