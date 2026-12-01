use tauri::{AppHandle, State};

use super::CommandResult;
use crate::accounts::{Account, AccountKind, AccountPatch, NewAccount, user_agent};
use crate::app::effects;
use crate::app::state::AppState;
use crate::i18n::tr;

#[tauri::command]
pub fn accounts_list(state: State<'_, AppState>) -> CommandResult<Vec<Account>> {
    Ok(state.accounts_in_use()?)
}

// Commands that may create or recreate webviews are async: creating a
// WebView2 instance inside a synchronous command deadlocks on Windows.

#[tauri::command]
pub async fn accounts_create(
    app: AppHandle,
    state: State<'_, AppState>,
    account: NewAccount,
) -> CommandResult<Account> {
    let system = state.settings.get().system;
    if account.kind == AccountKind::WhatsappWeb && !system.whatsapp_web_enabled {
        return Err(tr("WhatsApp Web is turned off.").into());
    }
    let created =
        state
            .accounts
            .create_within(account, system.max_accounts, system.whatsapp_web_enabled)?;
    effects::accounts_changed(&app)?;
    Ok(created)
}

#[tauri::command]
pub async fn accounts_update(
    app: AppHandle,
    state: State<'_, AppState>,
    id: i64,
    patch: AccountPatch,
) -> CommandResult<Account> {
    let before = state.accounts.get(id)?;
    let updated = state.accounts.update(id, patch)?;
    if before.user_agent != updated.user_agent {
        state.webviews.recreate(&app, id)?;
    }
    if before.zoom != updated.zoom {
        state.webviews.set_zoom(&app, id, updated.zoom);
    }
    effects::accounts_changed(&app)?;
    Ok(updated)
}

#[tauri::command]
pub async fn accounts_delete(
    app: AppHandle,
    state: State<'_, AppState>,
    id: i64,
) -> CommandResult<()> {
    // Account 1 is ZapZap's `storage-whats`, the default account.
    if id == crate::accounts::DEFAULT_ACCOUNT_ID {
        return Err(tr("the default account cannot be removed").into());
    }
    state.accounts.delete(id)?;
    // The session and the webview release their files before the data
    // directories go.
    crate::evolution::stop(&app, id).await;
    close_webview(&app, id).await;
    let _ = std::fs::remove_dir_all(state.paths.profile_dir(id));
    let _ = std::fs::remove_dir_all(state.paths.evolution_dir(id));
    for key in [
        crate::secrets::evolution_admin_key(id),
        crate::secrets::evolution_instance_token(id),
    ] {
        let _ = state.secrets.delete(&key);
    }
    let snapshot = state.unread.remove(id);
    effects::on_unread_changed(&app, &snapshot);
    effects::accounts_changed(&app)?;
    Ok(())
}

/// Close the account's webview and wait, for a bounded time, until it is gone.
async fn close_webview(app: &AppHandle, id: i64) {
    let label = crate::webview::manager::label(id);
    let Some(webview) = tauri::Manager::get_webview(app, &label) else {
        return;
    };
    let _ = webview.close();
    for _ in 0..20 {
        if tauri::Manager::get_webview(app, &label).is_none() {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    }
    // The web engine flushes the profile as the view goes away.
    tokio::time::sleep(std::time::Duration::from_millis(300)).await;
}

#[tauri::command]
pub async fn accounts_reorder(
    app: AppHandle,
    state: State<'_, AppState>,
    ids: Vec<i64>,
) -> CommandResult<()> {
    state.accounts.reorder(&ids)?;
    effects::accounts_changed(&app)?;
    Ok(())
}

#[tauri::command]
pub fn user_agent_presets() -> Vec<&'static str> {
    user_agent::keys()
}

/// Let the user pick an image and return it as a normalized PNG data URL.
/// The UI never receives the path, only the decoded photo.
#[tauri::command]
pub async fn account_photo_pick(app: AppHandle, title: String) -> CommandResult<Option<String>> {
    use tauri_plugin_dialog::DialogExt;
    let Some(path) = app
        .dialog()
        .file()
        .set_title(title)
        .add_filter(tr("Images"), &["png", "jpg", "jpeg", "webp", "gif", "bmp"])
        .blocking_pick_file()
        .and_then(|p| p.into_path().ok())
    else {
        return Ok(None);
    };
    let bytes = tokio::fs::read(&path).await?;
    Ok(Some(crate::accounts::avatar::normalize_to_data_url(
        &bytes,
    )?))
}
