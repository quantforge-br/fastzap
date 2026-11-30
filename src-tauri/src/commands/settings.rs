use serde_json::Value;
use tauri::{AppHandle, State};

use super::CommandResult;
use crate::app::effects;
use crate::app::state::AppState;
use crate::settings::Settings;

#[tauri::command]
pub fn settings_get(state: State<'_, AppState>) -> Settings {
    state.settings.get()
}

/// Async because settings changes may recreate webviews (see `accounts`).
#[tauri::command]
pub async fn settings_patch(
    app: AppHandle,
    state: State<'_, AppState>,
    patch: Value,
) -> CommandResult<Settings> {
    let changed = state.settings.patch(&patch)?;
    Ok(effects::settings_changed(&app, &changed.old))
}

/// Resolved interface locale (`ll_CC`); `"system"` follows the OS.
#[tauri::command]
pub fn app_locale(state: State<'_, AppState>) -> String {
    crate::i18n::resolve_locale(&state.settings.get().system.interface_language)
}
