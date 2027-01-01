mod capture;
mod catalog_download;
mod settings;
mod update;

use albion_core::catalog::{Catalog, CraftingRecipe, ItemEntry};
use albion_core::crafting::{simulate_crafting, CraftingSimulationInput, CraftingSimulationResult};
use albion_core::engine::{AnalyzerEngine, AppSnapshot, ArchivedSession, MeterSnapshot};
use capture::{now_unix_ms, start_background_capture, CaptureStatus};
use core::sync::atomic::{AtomicBool, Ordering};
use core::time::Duration;
use serde::Serialize;
use std::collections::BTreeMap;
use std::io::ErrorKind;
use std::path::Path;
use std::sync::{Arc, Mutex, MutexGuard};
use tauri::{AppHandle, Manager, WebviewWindow, WindowEvent};
use tauri_plugin_dialog::DialogExt;

/// Only what never changes number. Items and spells move with each game patch: until the player
/// downloads the full catalogue, they are shown by number rather than under a wrong name.
const CATALOG_JSON: &str = include_str!("../../data/catalog.json");
const RECIPES_JSON: &str = include_str!("../../data/recipes.json");
/// Name of the history in the messages about failed writes.
const HISTORY: &str = "historique";
const HISTORY_FLUSH_INTERVAL: Duration = Duration::from_secs(10);

struct AppState {
    engine: Arc<Mutex<AnalyzerEngine>>,
    capture_status: Arc<Mutex<CaptureStatus>>,
    /// Held while the history is copied and written, so an older copy never lands after a newer one.
    history_write: Mutex<()>,
    /// Set when the saved history is still on disk but could not be read: writing would erase it.
    history_locked: AtomicBool,
    /// Bytes of the catalogue received so far, while it downloads.
    catalog_download: Mutex<Option<u64>>,
    /// Files that could not be read at startup.
    load_warnings: Mutex<Vec<String>>,
    /// Last failed write per data set, cleared by the next successful one.
    storage_errors: Mutex<BTreeMap<&'static str, String>>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct FullStatusResponse {
    snapshot: AppSnapshot,
    capture: CaptureStatus,
    #[serde(rename = "storageError")]
    storage_error: Option<String>,
    load_warnings: Vec<String>,
    catalog_download: Option<u64>,
}

fn lock_engine<'a>(
    state: &'a tauri::State<AppState>,
) -> Result<MutexGuard<'a, AnalyzerEngine>, String> {
    state
        .engine
        .lock()
        .map_err(|_| "verrou moteur indisponible".to_string())
}

#[tauri::command(async)]
fn get_state(state: tauri::State<AppState>) -> Result<FullStatusResponse, String> {
    let snapshot = lock_engine(&state)?.snapshot(now_unix_ms());

    let capture = state
        .capture_status
        .lock()
        .map_err(|_| "verrou capture indisponible".to_string())?
        .clone();
    let storage_error = state.storage_errors.lock().ok().and_then(|errors| {
        errors
            .iter()
            .next()
            .map(|(what, error)| format!("{what} : {error}"))
    });
    let load_warnings = state
        .load_warnings
        .lock()
        .map_err(|_| "verrou avertissements indisponible".to_string())?
        .clone();
    let catalog_download = state.catalog_download.lock().ok().and_then(|d| *d);
    Ok(FullStatusResponse {
        snapshot,
        capture,
        storage_error,
        load_warnings,
        catalog_download,
    })
}

#[tauri::command(async)]
fn reset_meter(state: tauri::State<AppState>) -> Result<FullStatusResponse, String> {
    lock_engine(&state)?.reset_meter();
    get_state(state)
}

#[tauri::command(async)]
fn reset_session(
    app: AppHandle,
    state: tauri::State<AppState>,
) -> Result<FullStatusResponse, String> {
    lock_engine(&state)?.reset_session(now_unix_ms());
    save_history(&app);
    get_state(state)
}

#[tauri::command(async)]
fn clear_dungeons(
    app: AppHandle,
    state: tauri::State<AppState>,
) -> Result<FullStatusResponse, String> {
    lock_engine(&state)?.clear_dungeons();
    save_history(&app);
    get_state(state)
}

#[tauri::command(async)]
fn clear_gathering(
    app: AppHandle,
    state: tauri::State<AppState>,
) -> Result<FullStatusResponse, String> {
    lock_engine(&state)?.clear_gathering();
    save_history(&app);
    get_state(state)
}

#[tauri::command(async)]
fn clear_loot(app: AppHandle, state: tauri::State<AppState>) -> Result<FullStatusResponse, String> {
    lock_engine(&state)?.clear_loot();
    save_history(&app);
    get_state(state)
}

#[tauri::command(async)]
fn clear_market_data(state: tauri::State<AppState>) -> Result<FullStatusResponse, String> {
    lock_engine(&state)?.clear_market_data();
    get_state(state)
}

#[tauri::command(async)]
fn take_snapshot(
    app: AppHandle,
    state: tauri::State<AppState>,
    label: Option<String>,
) -> Result<Option<MeterSnapshot>, String> {
    let saved = lock_engine(&state)?.take_snapshot(label, now_unix_ms());
    if saved.is_some() {
        save_history(&app);
    }
    Ok(saved)
}

#[tauri::command(async)]
fn get_snapshot(
    state: tauri::State<AppState>,
    id: String,
) -> Result<Option<MeterSnapshot>, String> {
    Ok(lock_engine(&state)?.meter_snapshot(&id).cloned())
}

#[tauri::command(async)]
fn delete_snapshot(
    app: AppHandle,
    state: tauri::State<AppState>,
    id: String,
) -> Result<bool, String> {
    let deleted = lock_engine(&state)?.delete_snapshot(&id);
    if deleted {
        save_history(&app);
    }
    Ok(deleted)
}

#[tauri::command(async)]
fn archive_session(
    app: AppHandle,
    state: tauri::State<AppState>,
    label: Option<String>,
) -> Result<Option<ArchivedSession>, String> {
    let archived = lock_engine(&state)?.archive_session(label, now_unix_ms());
    if archived.is_some() {
        save_history(&app);
    }
    Ok(archived)
}

#[tauri::command(async)]
fn get_archived_session(
    state: tauri::State<AppState>,
    id: String,
) -> Result<Option<ArchivedSession>, String> {
    Ok(lock_engine(&state)?.archived_session(&id).cloned())
}

#[tauri::command(async)]
fn delete_archived_session(
    app: AppHandle,
    state: tauri::State<AppState>,
    id: String,
) -> Result<bool, String> {
    let deleted = lock_engine(&state)?.delete_archived_session(&id);
    if deleted {
        save_history(&app);
    }
    Ok(deleted)
}

#[tauri::command]
fn calculate_crafting(input: CraftingSimulationInput) -> CraftingSimulationResult {
    simulate_crafting(&input)
}

#[tauri::command(async)]
fn get_crafting_recipe(
    state: tauri::State<AppState>,
    unique_name: String,
) -> Result<Option<CraftingRecipe>, String> {
    let eng = lock_engine(&state)?;
    Ok(eng.catalog.recipe(&unique_name))
}

/// Resolves with false when the player closes the dialog. Never on the main thread, which has to
/// draw that dialog.
#[tauri::command(async)]
fn export_loot_csv(window: WebviewWindow, state: tauri::State<AppState>) -> Result<bool, String> {
    let csv = lock_engine(&state)?.export_loot_csv();
    let Some(file) = window
        .dialog()
        .file()
        .set_parent(&window)
        .set_title("Exporter le butin")
        .set_file_name("butin-albion.csv")
        .add_filter("CSV", &["csv"])
        .blocking_save_file()
    else {
        return Ok(false);
    };
    let path = file.into_path().map_err(|e| e.to_string())?;
    // The mark tells spreadsheets that accents are UTF-8.
    std::fs::write(&path, format!("\u{feff}{csv}"))
        .map_err(|e| format!("{} : {e}", path.display()))?;
    Ok(true)
}

#[tauri::command(async)]
fn search_catalog_items(
    state: tauri::State<AppState>,
    query: String,
    limit: Option<usize>,
) -> Result<Vec<ItemEntry>, String> {
    let eng = lock_engine(&state)?;
    Ok(eng
        .catalog
        .search_items(&query, limit.unwrap_or(20))
        .into_iter()
        .cloned()
        .collect())
}

#[tauri::command]
async fn download_catalog(app: AppHandle) -> Result<(), String> {
    let state = app.state::<AppState>();
    let progress =
        || (state.catalog_download.lock()).map_err(|_| "verrou catalogue indisponible".to_string());
    {
        let mut received = progress()?;
        if received.is_some() {
            return Err("Le catalogue est déjà en cours de téléchargement.".into());
        }
        *received = Some(0);
    }
    let downloaded = catalog_download::download(|size| {
        if let Ok(Some(received)) = progress().as_deref_mut() {
            *received += size as u64;
        }
    })
    .await;
    let installed = match downloaded {
        Ok(dumps) => {
            let app = app.clone();
            tauri::async_runtime::spawn_blocking(move || install_catalog(&app, &dumps))
                .await
                .unwrap_or_else(|e| Err(e.to_string()))
        }
        Err(e) => Err(e),
    };
    *progress()? = None;
    installed.map_err(|e| format!("Catalogue non mis à jour. {e}"))
}

/// Reads the files beside the engine, which keeps counting, then swaps the catalogue.
fn install_catalog(app: &AppHandle, dumps: &catalog_download::Dumps) -> Result<(), String> {
    let state = app.state::<AppState>();
    let current = lock_engine(&state)?.catalog.clone();
    let mut catalog = catalog_download::merge(current, dumps)?;
    let _ = catalog.load_compact_recipes_json(RECIPES_JSON, false);
    let cache = catalog.export_raw();
    {
        let mut eng = lock_engine(&state)?;
        eng.catalog = catalog;
        eng.refresh_catalog_bindings();
    }
    let written = catalog_cache_path(app).and_then(|path| settings::save_data(&path, &cache));
    record_write(app, "catalogue", written);
    Ok(())
}

#[tauri::command]
fn relaunch_as_admin(app: AppHandle) -> Result<(), String> {
    save_history(&app);
    capture::relaunch_as_admin()?;
    app.exit(0);
    Ok(())
}

fn config_file_path(app: &AppHandle, filename: &str) -> Result<std::path::PathBuf, String> {
    let dir = app.path().app_config_dir().map_err(|e| e.to_string())?;
    Ok(dir.join(filename))
}

fn settings_path(app: &AppHandle) -> Result<std::path::PathBuf, String> {
    config_file_path(app, "settings.json")
}

fn history_path(app: &AppHandle) -> Result<std::path::PathBuf, String> {
    config_file_path(app, "session_history.json")
}

fn catalog_cache_path(app: &AppHandle) -> Result<std::path::PathBuf, String> {
    config_file_path(app, "catalog_cache.json")
}

/// The only place that writes the history, so a file not read yet, or unreadable, is never overwritten.
/// The engine is locked for the copy only: the capture goes on while the file is written.
fn save_history(app: &AppHandle) {
    let state = app.state::<AppState>();
    let Ok(_writing) = state.history_write.lock() else {
        return;
    };
    if state.history_locked.load(Ordering::Relaxed) {
        return;
    }
    let history = {
        let Ok(mut eng) = state.engine.lock() else {
            return;
        };
        let _ = eng.take_dirty_history();
        eng.export_history()
    };
    let written = history_path(app).and_then(|path| settings::save_data(&path, &history));
    record_write(app, HISTORY, written);
}

/// Saves what the capture recorded on its own. A failed write is retried even if nothing changed.
fn start_history_flush(app: AppHandle) {
    std::thread::spawn(move || loop {
        std::thread::sleep(HISTORY_FLUSH_INTERVAL);
        let state = app.state::<AppState>();
        let changed = (state.engine.lock()).is_ok_and(|mut eng| eng.take_dirty_history());
        let failed = (state.storage_errors.lock()).is_ok_and(|errors| errors.contains_key(HISTORY));
        if changed || failed {
            save_history(&app);
        }
    });
}

fn add_load_warning(app: &AppHandle, warning: String) {
    eprintln!("{warning}");
    if let Ok(mut warnings) = app.state::<AppState>().load_warnings.lock() {
        warnings.push(warning);
    }
}

/// Keeps write failures where `get_state` can show them instead of dropping them.
fn record_write(app: &AppHandle, what: &'static str, written: Result<(), String>) {
    if let Err(e) = &written {
        eprintln!("write failed ({what}): {e}");
    }
    if let Ok(mut errors) = app.state::<AppState>().storage_errors.lock() {
        match written {
            Ok(()) => errors.remove(what),
            Err(e) => errors.insert(what, e),
        };
    }
}

fn restore_history_file(eng: &mut AnalyzerEngine, path: &Path) -> Result<(), settings::Unreadable> {
    if let Some(history) = settings::load_data(path)? {
        eng.restore_history(history);
        eng.refresh_catalog_bindings();
    }
    Ok(())
}

fn read_cached_catalog(path: &Path) -> Result<Option<Catalog>, String> {
    match std::fs::read_to_string(path) {
        Ok(text) => Catalog::from_json_str(&text).map(Some),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e.to_string()),
    }
}

#[tauri::command]
fn load_settings(app: AppHandle) -> Result<settings::LoadedSettings, String> {
    settings::load(&settings_path(&app)?)
}

// On the main thread, like every command that is not `async`: two quick saves land in order.
#[tauri::command]
fn save_settings(app: AppHandle, settings: serde_json::Value) -> Result<(), String> {
    settings::save(&settings_path(&app)?, &settings)
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let now = now_unix_ms();
    let mut catalog =
        Catalog::from_json_str(CATALOG_JSON).expect("embedded data/catalog.json is valid");
    let _ = catalog.load_compact_recipes_json(RECIPES_JSON, false);
    let engine = Arc::new(Mutex::new(AnalyzerEngine::new(catalog, now)));
    let capture_status = Arc::new(Mutex::new(CaptureStatus::default()));
    start_background_capture(Arc::clone(&engine), Arc::clone(&capture_status));

    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(tauri_plugin_window_state::Builder::default().build())
        .manage(AppState {
            engine,
            capture_status,
            history_write: Mutex::new(()),
            history_locked: AtomicBool::new(true),
            catalog_download: Mutex::default(),
            load_warnings: Mutex::default(),
            storage_errors: Mutex::default(),
        })
        .on_window_event(|window, event| match event {
            WindowEvent::CloseRequested { .. } | WindowEvent::Destroyed => {
                let app = window.app_handle();
                if let Ok(mut eng) = app.state::<AppState>().engine.lock() {
                    let _ = eng.archive_session(None, now_unix_ms());
                }
                save_history(app);
            }
            _ => {}
        })
        .setup(move |app| {
            let handle = app.handle();
            // Restore cached catalog and persisted session history if present
            if let Ok(mut eng) = app.state::<AppState>().engine.lock() {
                if let Ok(cat_path) = catalog_cache_path(handle) {
                    match read_cached_catalog(&cat_path) {
                        Ok(None) => {}
                        Ok(Some(mut cached_cat)) => {
                            let _ = cached_cat.load_compact_recipes_json(RECIPES_JSON, false);
                            cached_cat.merge_missing_defaults(&eng.catalog);
                            if cached_cat.item_count() >= eng.catalog.item_count()
                                || cached_cat.spell_count() > eng.catalog.spell_count()
                                || cached_cat.recipe_count() > eng.catalog.recipe_count()
                                || cached_cat.cluster_count() > eng.catalog.cluster_count()
                            {
                                eng.catalog = cached_cat;
                            }
                        }
                        Err(e) => add_load_warning(
                            handle,
                            format!("Catalogue en cache illisible ({e}) : téléchargez-le à nouveau depuis les réglages."),
                        ),
                    }
                }
                match history_path(handle) {
                    Err(e) => add_load_warning(
                        handle,
                        format!("Dossier de données introuvable ({e}) : rien ne sera enregistré."),
                    ),
                    Ok(hist_path) => {
                    let restored = restore_history_file(&mut eng, &hist_path);
                    let may_write = restored.as_ref().map_or_else(|u| u.backup.is_some(), |()| true);
                    app.state::<AppState>()
                        .history_locked
                        .store(!may_write, Ordering::Relaxed);
                    if let Err(unreadable) = restored {
                        let outcome = match &unreadable.backup {
                            Some(copy) => format!("copie conservée dans {}", copy.display()),
                            None => format!(
                                "{} est laissé intact, rien ne sera enregistré jusqu'au prochain lancement",
                                hist_path.display()
                            ),
                        };
                        add_load_warning(
                            handle,
                            format!("Historique illisible ({}) : {outcome}.", unreadable.reason),
                        );
                    }
                    }
                }
                eng.refresh_catalog_bindings();
            }
            start_history_flush(app.handle().clone());
            update::check_in_background(app.handle().clone());
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            get_state,
            reset_meter,
            reset_session,
            clear_dungeons,
            clear_gathering,
            clear_loot,
            clear_market_data,
            archive_session,
            get_archived_session,
            delete_archived_session,
            take_snapshot,
            get_snapshot,
            delete_snapshot,
            calculate_crafting,
            get_crafting_recipe,
            export_loot_csv,
            search_catalog_items,
            download_catalog,
            relaunch_as_admin,
            load_settings,
            save_settings
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}

#[cfg(test)]
mod tests {
    use super::*;
    use albion_core::events::AlbionTelemetryEvent;
    use albion_core::protocol16::FixPoint;

    fn engine() -> AnalyzerEngine {
        AnalyzerEngine::new(Catalog::from_json_str(CATALOG_JSON).unwrap(), 1_000)
    }

    #[test]
    fn harvested_t8_fiber_survives_a_restart() {
        let mut played = engine();
        played.ingest_telemetry_event(
            AlbionTelemetryEvent::UpdateMoney {
                object_id: 7,
                current_player_silver: FixPoint::from_f64(51_000.0),
            },
            1_050,
        );
        played.ingest_telemetry_event(
            AlbionTelemetryEvent::HarvestFinished {
                user_object_id: 7,
                harvest_object_id: 9,
                item_id: 4021,
                standard_amount: 3,
                collector_bonus_amount: 0,
                premium_bonus_amount: 1,
            },
            1_100,
        );
        let history = played.export_history();
        assert_eq!(history.gathering_log.len(), 1);
        let path = std::env::temp_dir().join(format!(
            "albion-stats-test-restart-{}.json",
            std::process::id()
        ));
        settings::save_data(&path, &history).unwrap();

        let mut restarted = engine();
        restore_history_file(&mut restarted, &path).unwrap();

        assert_eq!(restarted.export_history(), history);
        assert!(path.exists());
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn a_corrupt_history_is_kept_after_a_restart() {
        let dir = std::env::temp_dir().join(format!(
            "albion-stats-test-corrupt-history-{}",
            std::process::id()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("session_history.json");

        for content in ["{ \"lootLog\": [tronqué", "42", "{ \"autre\": 1 }"] {
            std::fs::write(&path, content).unwrap();
            let mut restarted = engine();
            let unreadable = restore_history_file(&mut restarted, &path).unwrap_err();
            settings::save_data(&path, &restarted.export_history()).unwrap();

            let backup = unreadable.backup.expect("moved aside");
            assert_eq!(std::fs::read_to_string(backup).unwrap(), content);
        }
        assert!(dir.join("session_history.json.bad").exists());
        assert!(dir.join("session_history.json.bad2").exists());
        assert!(dir.join("session_history.json.bad3").exists());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_history_that_cannot_be_read_is_reported_as_still_in_place() {
        let dir =
            std::env::temp_dir().join(format!("albion-stats-test-locked-{}", std::process::id()));
        // A folder where the file should be: reading fails and nothing can be moved aside.
        std::fs::create_dir_all(&dir).unwrap();
        let unreadable = restore_history_file(&mut engine(), &dir).unwrap_err();
        assert!(unreadable.backup.is_none());
        assert!(dir.exists());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_missing_history_is_not_a_problem() {
        let path = std::env::temp_dir().join("albion-stats-test-no-such-history.json");
        restore_history_file(&mut engine(), &path).unwrap();
    }
}
