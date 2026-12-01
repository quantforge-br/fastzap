//! Shared application state registered with `app.manage()`.

use std::sync::Arc;

use crate::accounts::{Account, AccountError, AccountStore};
use crate::downloads::Downloads;
use crate::paths::AppPaths;
use crate::secrets::SecretStore;
use crate::settings::store::SettingsStore;
use crate::webview::manager::WebviewManager;
use crate::webview::unread::UnreadRegistry;

pub struct AppState {
    pub paths: AppPaths,
    pub settings: SettingsStore,
    pub accounts: AccountStore,
    pub secrets: Arc<dyn SecretStore>,
    pub webviews: WebviewManager,
    pub unread: UnreadRegistry,
    pub downloads: Downloads,
    pub permissions: crate::permissions::Granted,
    pub spellcheck: crate::spellcheck::Spellcheck,
}

impl AppState {
    /// The stored accounts, without the WhatsApp Web ones while that mode is
    /// off. Everything shown or driven by the app goes through this list.
    pub fn accounts_in_use(&self) -> Result<Vec<Account>, AccountError> {
        Ok(crate::accounts::in_use(
            self.accounts.list()?,
            self.settings.get().system.whatsapp_web_enabled,
        ))
    }
}
