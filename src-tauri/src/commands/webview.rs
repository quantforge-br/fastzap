//! Commands from the local UI that drive account webviews.

use tauri::{AppHandle, Emitter, State};

use super::CommandResult;
use crate::accounts::AccountKind;
use crate::app::actions;
use crate::app::events::LAYOUT_CHANGED;
use crate::app::state::AppState;
use crate::i18n::tr;
use crate::webview::deeplink::{self, ChatTarget, RegionCallingCode};
use crate::webview::manager::{LayoutState, Rect};
use crate::webview::scripts;
use crate::webview::unread::UnreadSnapshot;

#[tauri::command]
pub fn layout_get(state: State<'_, AppState>) -> LayoutState {
    state.webviews.state()
}

#[tauri::command]
pub fn layout_set_bounds(app: AppHandle, state: State<'_, AppState>, bounds: Rect) {
    state.webviews.set_bounds(&app, bounds);
}

#[tauri::command]
pub fn layout_set_overlay(app: AppHandle, state: State<'_, AppState>, overlay: bool) {
    state.webviews.set_overlay(&app, overlay);
    let _ = app.emit(LAYOUT_CHANGED, state.webviews.state());
}

#[tauri::command]
pub fn account_activate(app: AppHandle, id: i64) {
    actions::activate(&app, id);
}

#[tauri::command]
pub fn app_action(app: AppHandle, action: String) {
    actions::dispatch(&app, &action);
}

/// Answer of the close confirmation dialog; only called when confirmed.
#[tauri::command]
pub fn app_close_confirmed(app: AppHandle, quit: bool, dont_ask_again: bool) {
    crate::app::lifecycle::close_confirmed(&app, quit, dont_ask_again);
}

/// `XDG_CURRENT_DESKTOP`, which picks the default CSR button theme.
#[tauri::command]
pub fn app_desktop() -> String {
    std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_default()
}

#[tauri::command]
pub fn unread_get(state: State<'_, AppState>) -> UnreadSnapshot {
    state.unread.snapshot()
}

#[tauri::command]
pub fn account_sync_photo(app: AppHandle, state: State<'_, AppState>, id: i64) {
    state.webviews.eval(&app, id, scripts::read_profile_photo());
}

#[tauri::command]
pub fn calling_codes() -> Vec<RegionCallingCode> {
    deeplink::region_calling_codes()
}

/// Validate a number and open the conversation in the given (or active) account.
#[tauri::command]
pub fn open_chat_by_number(
    app: AppHandle,
    state: State<'_, AppState>,
    target: ChatTarget,
    account_id: Option<i64>,
) -> CommandResult<()> {
    let target = deeplink::validate_chat_target(&target)?;
    let id = account_id
        .or_else(|| state.webviews.active())
        .ok_or(tr("no active account"))?;
    let account = state.accounts.get(id)?;
    if !account.enabled {
        return Err(tr("The account is disabled.").into());
    }
    if account.kind == AccountKind::EvolutionGo {
        // The native chat has no draft to fill from here.
        if !target.message.is_empty() {
            return Err(tr("Evolution Go accounts open the chat without a message.").into());
        }
        let chat = format!(
            "{}{}@s.whatsapp.net",
            target.country_code, target.national_number
        );
        if !crate::evolution::open_chat(&app, id, &chat) {
            return Err(tr("not running").into());
        }
    } else {
        state
            .webviews
            .navigate(&app, id, deeplink::open_chat_url(&target));
    }
    actions::activate(&app, id);
    Ok(())
}
