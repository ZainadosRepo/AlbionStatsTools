mod capture;
mod settings;
mod update;

use albion_core::catalog::{Catalog, CraftingRecipe, ItemEntry};
use albion_core::crafting::{simulate_crafting, CraftingSimulationInput, CraftingSimulationResult};
use albion_core::engine::{
    AnalyzerEngine, AppSnapshot, ArchivedSession, MeterSnapshot, PersistedHistory,
};
use capture::{now_unix_ms, start_background_capture, CaptureStatus};
use core::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use serde::Serialize;
use std::collections::BTreeMap;
use std::io::ErrorKind;
use std::path::Path;
use std::sync::{Arc, Mutex};
use tauri::{AppHandle, Manager, WindowEvent};

const CATALOG_JSON: &str = include_str!("../../data/catalog.json");
const RECIPES_JSON: &str = include_str!("../../data/recipes.json");
const LIVE_HISTORY_FLUSH_INTERVAL_MS: u64 = 10_000;

struct AppState {
    engine: Arc<Mutex<AnalyzerEngine>>,
    capture_status: Arc<Mutex<CaptureStatus>>,
    last_history_flush_ms: AtomicU64,
    /// Set when the saved history is still on disk but could not be read: writing would erase it.
    history_locked: AtomicBool,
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
}

#[tauri::command]
fn get_state(app: AppHandle, state: tauri::State<AppState>) -> Result<FullStatusResponse, String> {
    let now = now_unix_ms();
    let mut history_to_flush = None;
    let snapshot = {
        let mut eng = state
            .engine
            .lock()
            .map_err(|_| "verrou moteur indisponible".to_string())?;
        let last_flush = state.last_history_flush_ms.load(Ordering::Relaxed);
        if now.saturating_sub(last_flush) >= LIVE_HISTORY_FLUSH_INTERVAL_MS {
            // A failed write is retried even if nothing changed since.
            let retry = state
                .storage_errors
                .lock()
                .is_ok_and(|errors| errors.contains_key("historique"));
            if eng.take_dirty_history() || retry {
                state.last_history_flush_ms.store(now, Ordering::Relaxed);
                history_to_flush = Some(eng.export_history());
            }
        }
        eng.snapshot(now)
    };

    if let Some(history) = history_to_flush {
        persist_history(&app, &history);
    }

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
    Ok(FullStatusResponse {
        snapshot,
        capture,
        storage_error,
        load_warnings,
    })
}

#[tauri::command]
fn reset_meter(
    app: AppHandle,
    state: tauri::State<AppState>,
) -> Result<FullStatusResponse, String> {
    {
        let mut eng = state
            .engine
            .lock()
            .map_err(|_| "verrou moteur indisponible".to_string())?;
        eng.reset_meter();
    }
    get_state(app, state)
}

#[tauri::command]
fn reset_session(
    app: AppHandle,
    state: tauri::State<AppState>,
) -> Result<FullStatusResponse, String> {
    let now = now_unix_ms();
    {
        let mut eng = state
            .engine
            .lock()
            .map_err(|_| "verrou moteur indisponible".to_string())?;
        eng.reset_session(now);
        persist_history_best_effort(&app, &eng);
    }
    get_state(app, state)
}

#[tauri::command]
fn clear_dungeons(
    app: AppHandle,
    state: tauri::State<AppState>,
) -> Result<FullStatusResponse, String> {
    {
        let mut eng = state
            .engine
            .lock()
            .map_err(|_| "verrou moteur indisponible".to_string())?;
        eng.clear_dungeons();
        persist_history_best_effort(&app, &eng);
    }
    get_state(app, state)
}

#[tauri::command]
fn clear_gathering(
    app: AppHandle,
    state: tauri::State<AppState>,
) -> Result<FullStatusResponse, String> {
    {
        let mut eng = state
            .engine
            .lock()
            .map_err(|_| "verrou moteur indisponible".to_string())?;
        eng.clear_gathering();
        persist_history_best_effort(&app, &eng);
    }
    get_state(app, state)
}

#[tauri::command]
fn clear_loot(app: AppHandle, state: tauri::State<AppState>) -> Result<FullStatusResponse, String> {
    {
        let mut eng = state
            .engine
            .lock()
            .map_err(|_| "verrou moteur indisponible".to_string())?;
        eng.clear_loot();
        persist_history_best_effort(&app, &eng);
    }
    get_state(app, state)
}

#[tauri::command]
fn clear_market_data(
    app: AppHandle,
    state: tauri::State<AppState>,
) -> Result<FullStatusResponse, String> {
    {
        let mut eng = state
            .engine
            .lock()
            .map_err(|_| "verrou moteur indisponible".to_string())?;
        eng.clear_market_data();
    }
    get_state(app, state)
}

#[tauri::command]
fn clear_all_data(
    app: AppHandle,
    state: tauri::State<AppState>,
) -> Result<FullStatusResponse, String> {
    let now = now_unix_ms();
    {
        let mut eng = state
            .engine
            .lock()
            .map_err(|_| "verrou moteur indisponible".to_string())?;
        eng.clear_all_history(now);
        persist_history_best_effort(&app, &eng);
    }
    get_state(app, state)
}

#[tauri::command]
fn take_snapshot(
    app: AppHandle,
    state: tauri::State<AppState>,
    label: Option<String>,
) -> Result<Option<MeterSnapshot>, String> {
    let now = now_unix_ms();
    let mut eng = state
        .engine
        .lock()
        .map_err(|_| "verrou moteur indisponible".to_string())?;
    let snap = eng.take_snapshot(label, now);
    if snap.is_some() {
        let _ = eng.take_dirty_history();
        persist_history_best_effort(&app, &eng);
    }
    Ok(snap)
}

#[tauri::command]
fn delete_snapshot(
    app: AppHandle,
    state: tauri::State<AppState>,
    id: String,
) -> Result<bool, String> {
    let mut eng = state
        .engine
        .lock()
        .map_err(|_| "verrou moteur indisponible".to_string())?;
    let deleted = eng.delete_snapshot(&id);
    if deleted {
        let _ = eng.take_dirty_history();
        persist_history_best_effort(&app, &eng);
    }
    Ok(deleted)
}

#[tauri::command]
fn archive_session(
    app: AppHandle,
    state: tauri::State<AppState>,
    label: Option<String>,
) -> Result<Option<ArchivedSession>, String> {
    let now = now_unix_ms();
    let mut eng = state
        .engine
        .lock()
        .map_err(|_| "verrou moteur indisponible".to_string())?;
    let archived = eng.archive_session(label, now);
    if archived.is_some() {
        let _ = eng.take_dirty_history();
        persist_history_best_effort(&app, &eng);
    }
    Ok(archived)
}

#[tauri::command]
fn delete_archived_session(
    app: AppHandle,
    state: tauri::State<AppState>,
    id: String,
) -> Result<bool, String> {
    let mut eng = state
        .engine
        .lock()
        .map_err(|_| "verrou moteur indisponible".to_string())?;
    let deleted = eng.delete_archived_session(&id);
    if deleted {
        let _ = eng.take_dirty_history();
        persist_history_best_effort(&app, &eng);
    }
    Ok(deleted)
}

#[tauri::command]
fn calculate_crafting(input: CraftingSimulationInput) -> CraftingSimulationResult {
    simulate_crafting(&input)
}

#[tauri::command]
fn get_crafting_recipe(
    state: tauri::State<AppState>,
    unique_name: String,
) -> Result<Option<CraftingRecipe>, String> {
    let eng = state
        .engine
        .lock()
        .map_err(|_| "verrou moteur indisponible".to_string())?;
    Ok(eng.catalog.recipe(&unique_name))
}

#[tauri::command]
fn export_loot_csv(state: tauri::State<AppState>) -> Result<String, String> {
    let eng = state
        .engine
        .lock()
        .map_err(|_| "verrou moteur indisponible".to_string())?;
    Ok(eng.export_loot_csv())
}

#[tauri::command]
fn list_catalog_items(state: tauri::State<AppState>) -> Result<Vec<ItemEntry>, String> {
    let eng = state
        .engine
        .lock()
        .map_err(|_| "verrou moteur indisponible".to_string())?;
    Ok(eng.catalog.all_items().into_iter().cloned().collect())
}

#[tauri::command]
fn search_catalog_items(
    state: tauri::State<AppState>,
    query: String,
    limit: Option<usize>,
) -> Result<Vec<ItemEntry>, String> {
    let eng = state
        .engine
        .lock()
        .map_err(|_| "verrou moteur indisponible".to_string())?;
    Ok(eng
        .catalog
        .search_items(&query, limit.unwrap_or(20))
        .into_iter()
        .cloned()
        .collect())
}

#[tauri::command]
fn import_ao_bin_dumps(
    app: AppHandle,
    state: tauri::State<AppState>,
    json_text: String,
    world_json: Option<String>,
    spells_xml: Option<String>,
    items_xml: Option<String>,
) -> Result<usize, String> {
    let mut eng = state
        .engine
        .lock()
        .map_err(|_| "verrou moteur indisponible".to_string())?;
    let mut added = eng.catalog.merge_ao_bin_dumps_items(&json_text)?;
    if let Some(w_json) = world_json {
        if !w_json.trim().is_empty() {
            added += eng.catalog.merge_ao_bin_dumps_world(&w_json)?;
        }
    }
    if let Some(s_xml) = spells_xml {
        if !s_xml.trim().is_empty() {
            added += eng.catalog.merge_ao_bin_dumps_spells_xml(&s_xml)?;
        }
    }
    if let Some(i_xml) = items_xml {
        if !i_xml.trim().is_empty() {
            added += eng.catalog.merge_ao_bin_dumps_items_xml(&i_xml)?;
        }
    }
    let _ = eng.catalog.load_compact_recipes_json(RECIPES_JSON, false);
    eng.refresh_catalog_bindings();
    let written = catalog_cache_path(&app)
        .and_then(|path| settings::save_data(&path, &eng.catalog.export_raw()));
    record_write(&app, "catalogue", written);
    Ok(added)
}

#[tauri::command]
fn relaunch_as_admin(app: AppHandle) -> Result<(), String> {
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

fn persist_history_best_effort(app: &AppHandle, eng: &AnalyzerEngine) {
    persist_history(app, &eng.export_history());
}

/// The only place that writes the history, so a file not read yet, or unreadable, is never overwritten.
fn persist_history(app: &AppHandle, history: &PersistedHistory) {
    if app
        .state::<AppState>()
        .history_locked
        .load(Ordering::Relaxed)
    {
        return;
    }
    let written = history_path(app).and_then(|path| settings::save_data(&path, history));
    record_write(app, "historique", written);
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
            last_history_flush_ms: AtomicU64::new(now),
            history_locked: AtomicBool::new(true),
            load_warnings: Mutex::default(),
            storage_errors: Mutex::default(),
        })
        .on_window_event(|window, event| match event {
            WindowEvent::CloseRequested { .. } | WindowEvent::Destroyed => {
                let app = window.app_handle();
                if let Ok(mut eng) = app.state::<AppState>().engine.lock() {
                    let _ = eng.archive_session(None, now_unix_ms());
                    let _ = eng.take_dirty_history();
                    persist_history_best_effort(app, &eng);
                }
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
                            format!("Catalogue en cache illisible ({e}) : synchronisez-le à nouveau."),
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
                    if eng.take_dirty_history() {
                        persist_history_best_effort(handle, &eng);
                    }
                    }
                }
                eng.refresh_catalog_bindings();
            }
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
            clear_all_data,
            archive_session,
            delete_archived_session,
            take_snapshot,
            delete_snapshot,
            calculate_crafting,
            get_crafting_recipe,
            export_loot_csv,
            list_catalog_items,
            search_catalog_items,
            import_ao_bin_dumps,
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
        let dir =
            std::env::temp_dir().join(format!("albion-stats-test-corrupt-{}", std::process::id()));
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
