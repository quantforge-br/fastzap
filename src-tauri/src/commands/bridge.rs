//! Commands callable from https://web.whatsapp.com (see capabilities/whatsapp-remote.json).
//! The calling account is always derived from the webview label, never from arguments.

use tauri::menu::{Menu, MenuEvent, MenuItem};
use tauri::{AppHandle, LogicalPosition, Manager, Webview};

use super::CommandResult;
use crate::accounts::AccountPatch;
use crate::app::{actions, effects, state::AppState, theme};
use crate::i18n::tr;
use crate::webview::manager::{account_id_from_label, interface_scale};
use crate::webview::{scripts, unread};

fn caller(webview: &Webview) -> CommandResult<i64> {
    Ok(account_id_from_label(webview.label()).ok_or(tr("not an account webview"))?)
}

#[tauri::command]
pub fn wa_title_changed(app: AppHandle, webview: Webview, title: String) -> CommandResult<()> {
    let id = caller(&webview)?;
    let state = app.state::<AppState>();
    if let Some(snapshot) = state.unread.set(id, unread::count_from_title(&title)) {
        effects::on_unread_changed(&app, &snapshot);
    }
    Ok(())
}

/// Shortcuts a page may trigger. Clipboard access is excluded: on Linux the
/// paste shortcut is handled natively before the page sees the key, and
/// elsewhere it is only honored while the window has focus.
const REMOTE_ACTIONS: &[&str] = &[
    "reload",
    "fullscreen",
    "theme_auto",
    "theme_light",
    "theme_dark",
    "quit",
    "hide",
    "settings",
    "zoom_reset",
    "zoom_in",
    "zoom_out",
    "toggle_grid",
    "downloads",
    "add_account",
    "open_chat_by_number",
    "new_chat",
    "show_shortcuts",
    "devtools",
];

fn remote_action_allowed(action: &str) -> bool {
    REMOTE_ACTIONS.contains(&action)
        || action
            .strip_prefix("account_")
            .is_some_and(|n| matches!(n.parse::<u8>(), Ok(1..=9)))
}

/// Why a page's shortcut request is refused, if it is. Only the account shown
/// in the focused window may send one, so a hidden account cannot act or read
/// the clipboard while the user works elsewhere.
fn shortcut_refusal(action: &str, shown: bool, focused: bool) -> Option<&'static str> {
    if action == "paste_plain_text" {
        // Linux handles the paste natively, out of the page's reach.
        let allowed = !cfg!(target_os = "linux") && shown && focused;
        return (!allowed).then_some("paste is not allowed from the page");
    }
    if !remote_action_allowed(action) || !shown || !focused {
        return Some("action is not allowed from the page");
    }
    None
}

#[tauri::command]
pub fn wa_shortcut(app: AppHandle, webview: Webview, action: String) -> CommandResult<()> {
    let id = caller(&webview)?;
    let shown = app.state::<AppState>().webviews.placed_rect(id).is_some();
    let focused = webview.window().is_focused().unwrap_or(false);
    if let Some(reason) = shortcut_refusal(&action, shown, focused) {
        return Err(tr(reason).into());
    }
    actions::dispatch_for(&app, &action, Some(id));
    Ok(())
}

#[tauri::command]
pub fn wa_theme_event(
    app: AppHandle,
    webview: Webview,
    event: String,
    message: Option<String>,
) -> CommandResult<()> {
    caller(&webview)?;
    let state = app.state::<AppState>();
    match event.as_str() {
        // WhatsApp's own theme setting is overridden by FastZap's, as in ZapZap.
        "ready" | "changed" => {
            let dark = theme::is_dark(&app, &state.settings.get());
            webview.eval(scripts::apply_theme(dark))?;
        }
        "selector_ready" => effects::refresh_account_selectors(&app),
        "failed" => {
            log::warn!(
                "WhatsApp Web theme controller failed: {}",
                message.unwrap_or_default()
            );
        }
        _ => {}
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{below_button, remote_action_allowed, shortcut_refusal};

    #[test]
    fn the_account_selector_opens_below_its_button_at_the_page_zoom() {
        assert_eq!(
            below_button([10.0, 20.0, 30.0, 40.0], 1.5),
            Some((15.0, 90.0))
        );
        assert_eq!(below_button([f64::NAN, 0.0, 0.0, 0.0], 1.0), None);
        assert_eq!(below_button([0.0, f64::INFINITY, 0.0, 0.0], 1.0), None);
    }

    #[test]
    fn only_the_shown_focused_account_sends_shortcuts() {
        assert_eq!(shortcut_refusal("reload", true, true), None);
        assert!(shortcut_refusal("reload", false, true).is_some());
        assert!(shortcut_refusal("reload", true, false).is_some());
        assert!(shortcut_refusal("toggle_mute", true, true).is_some());
        assert!(shortcut_refusal("paste_plain_text", false, true).is_some());
        assert!(shortcut_refusal("paste_plain_text", true, false).is_some());
        assert_eq!(
            shortcut_refusal("paste_plain_text", true, true).is_none(),
            !cfg!(target_os = "linux")
        );
    }

    #[test]
    fn only_listed_actions_are_remote() {
        assert!(remote_action_allowed("reload"));
        assert!(remote_action_allowed("account_9"));
        assert!(!remote_action_allowed("account_0"));
        assert!(!remote_action_allowed("account_10"));
        assert!(!remote_action_allowed("paste_plain_text"));
        assert!(!remote_action_allowed("toggle_mute"));
        assert!(!remote_action_allowed("report_problem"));
    }

    #[test]
    fn page_shortcuts_only_send_allowed_actions() {
        // Windows checkouts may convert the script to CRLF line endings.
        let source = include_str!("../webview/scripts/bridge.js").replace("\r\n", "\n");
        let start = source
            .find("const shortcutFor = (event) => {")
            .expect("shortcutFor in bridge.js");
        let block = &source[start..];
        let block = &block[..block.find("\n  };\n").expect("end of shortcutFor")];
        let actions: Vec<String> = block
            .split("return \"")
            .skip(1)
            .filter_map(|rest| {
                let (literal, after) = rest.split_once('"')?;
                // `return "account_" + key` builds account_1 … account_9.
                Some(if after.starts_with(" + key") {
                    format!("{literal}1")
                } else {
                    literal.to_owned()
                })
            })
            .collect();
        assert!(
            actions.iter().any(|a| a == "reload"),
            "no actions found in shortcutFor"
        );
        for action in &actions {
            assert!(
                remote_action_allowed(action) || action == "paste_plain_text",
                "{action} is not in REMOTE_ACTIONS"
            );
        }
    }
}

pub const SELECT_ACCOUNT_MENU_PREFIX: &str = "select-account:";

/// Integrated account selector: a native popup listing the other enabled
/// accounts below the page's button, like ZapZap's selector popover.
#[tauri::command]
pub fn wa_open_account_selector(
    app: AppHandle,
    webview: Webview,
    rect: [f64; 4],
) -> CommandResult<()> {
    let id = caller(&webview)?;
    let state = app.state::<AppState>();
    let settings = state.settings.get();
    if !settings.appearance.integrated_account_selector_enabled {
        return Ok(());
    }
    let Some(origin) = state.webviews.placed_rect(id) else {
        return Ok(());
    };
    // CSS pixels of the page, as zoomed by `WebviewManager`.
    let zoom = state.accounts.get(id).map(|a| a.zoom).unwrap_or(1.0) * interface_scale(&settings);
    let Some((dx, dy)) = below_button(rect, zoom) else {
        return Ok(());
    };
    let unread = state.unread.snapshot();
    let menu = Menu::new(&app)?;
    let mut others = 0;
    for account in state.accounts_in_use()? {
        if account.id == id || !account.enabled {
            continue;
        }
        let label = match unread.per_account.get(&account.id) {
            Some(count) if *count > 0 => format!("{} ({count})", account.name),
            _ => account.name.clone(),
        };
        menu.append(&MenuItem::with_id(
            &app,
            format!("{SELECT_ACCOUNT_MENU_PREFIX}{}", account.id),
            label,
            true,
            None::<&str>,
        )?)?;
        others += 1;
    }
    if others == 0 {
        menu.append(&MenuItem::new(
            &app,
            tr("No active accounts to display."),
            false,
            None::<&str>,
        )?)?;
    }
    webview
        .window()
        .popup_menu_at(&menu, LogicalPosition::new(origin.x + dx, origin.y + dy))?;
    Ok(())
}

/// Where the selector opens inside the page, in logical pixels: below the
/// button at `rect` (CSS pixels at `zoom`). `None` for a malformed rect.
fn below_button(rect: [f64; 4], zoom: f64) -> Option<(f64, f64)> {
    let [x, y, _w, h] = rect;
    let point = (x * zoom, (y + h) * zoom);
    (point.0.is_finite() && point.1.is_finite()).then_some(point)
}

/// Activate the account picked in the integrated selector.
pub fn on_menu_event<R: tauri::Runtime>(app: &AppHandle<R>, event: MenuEvent) {
    if let Some(id) = event
        .id()
        .as_ref()
        .strip_prefix(SELECT_ACCOUNT_MENU_PREFIX)
        .and_then(|id| id.parse().ok())
    {
        actions::activate(app, id);
    }
}

#[tauri::command]
pub async fn wa_notify(
    app: AppHandle,
    webview: Webview,
    notification: crate::notifications::policy::WebNotification,
) -> CommandResult<()> {
    let id = caller(&webview)?;
    crate::notifications::notify(&app, id, notification).await;
    Ok(())
}

#[tauri::command]
pub async fn wa_notification_close(app: AppHandle, webview: Webview, id: u64) -> CommandResult<()> {
    let account_id = caller(&webview)?;
    crate::notifications::close_web(&app, account_id, id).await;
    Ok(())
}

#[tauri::command]
pub async fn wa_profile_photo(
    app: AppHandle,
    webview: Webview,
    url: Option<String>,
) -> CommandResult<()> {
    let id = caller(&webview)?;
    let url = url.ok_or(tr("no profile photo available"))?;
    let photo = crate::accounts::avatar::download(&url).await?;
    let state = app.state::<AppState>();
    let current = state.accounts.get(id)?.icon;
    let icon = crate::accounts::icon::with_photo(current.as_deref(), photo);
    state.accounts.update(
        id,
        AccountPatch {
            icon: Some(Some(icon)),
            ..Default::default()
        },
    )?;
    effects::emit_accounts(&app)?;
    Ok(())
}
