//! The taskbar apps: the list, the icons and reading the taskbar again. The list lives in the state (read from the cache at start, so the
//! phone has keys at once), is refreshed in the background when the pinned folder changed, and is rebuilt on "Atualizar". The apps
//! added in the manager (`customApps`) come after the pinned ones.
use ssd_core::sync::Locked;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use axum::body::Body;
use axum::http::{header, HeaderValue, StatusCode};
use axum::response::Response;
use serde_json::{json, Value};
use ssd_core::custom::{self, CustomApp};
use ssd_core::overrides::{self, Override};
use ssd_core::ports::Adopted;
use ssd_core::taskbar::{
    folder_signature, process_name, read_cache, to_apps, write_cache, App, Cache, TaskbarItem,
};

use crate::{error_json, with_security, AppState};

/// Every pinned item and the version of the list (it goes up whenever the list changes).
#[derive(Default)]
pub struct AppsState {
    pub items: Vec<TaskbarItem>,
    pub signature: String,
    pub rev: u64,
    /// the apps added in the manager, as the last look at them found them
    pub custom: Vec<Added>,
}

/// An added app and what was made of it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Added {
    pub app: CustomApp,
    pub adopted: Adopted,
    /// the shortcut in the data folder, the thing that is started
    pub lnk: String,
}

impl Added {
    fn key(&self) -> App {
        App {
            id: self.app.id.clone(),
            name: self.app.name.clone(),
            lnk: self.lnk.clone(),
            proc: process_name(&self.adopted.target),
            has_icon: self.adopted.has_icon,
            icon_version: self
                .adopted
                .icon_hash
                .as_deref()
                .map(|h| h.chars().take(8).collect())
                .unwrap_or_default(),
            // a shortcut that starts no file (a shell: item) has only itself to look for
            file: Some(if self.adopted.target.is_empty() {
                self.lnk.clone()
            } else {
                self.adopted.target.clone()
            }),
        }
    }
}

/// Where the shortcut of an added app is kept.
pub fn shortcut_of(data_dir: &Path, id: &str) -> PathBuf {
    data_dir.join("custom-apps").join(format!("{id}.lnk"))
}

/// An added app whose program (or shortcut) is not there anymore. Pinned apps are Windows' to keep.
pub fn is_missing(app: &App) -> bool {
    app.file
        .as_deref()
        .is_some_and(|file| !Path::new(file).exists() || !Path::new(&app.lnk).exists())
}

pub(crate) fn hidden(state: &AppState) -> Vec<String> {
    let config = state.config.locked();
    match config.get("hidden") {
        Some(Value::Array(ids)) => ids
            .iter()
            .filter_map(|v| v.as_str().map(str::to_owned))
            .collect(),
        _ => Vec::new(),
    }
}

/// Where the picture the person gave an app is kept.
pub fn own_icon(data_dir: &Path, id: &str) -> PathBuf {
    data_dir.join("custom-icons").join(format!("{id}.png"))
}

/// The apps as Windows and the added list say them: no name or picture of the person's over them.
pub fn originals(state: &AppState) -> Vec<App> {
    let apps = state.apps.locked();
    let mut list = to_apps(&apps.items, &[]);
    list.extend(apps.custom.iter().map(Added::key));
    list
}

/// The person's names and pictures, and the folder the pictures are in.
pub fn overrides_of(state: &AppState) -> (HashMap<String, Override>, PathBuf) {
    let config = state.config.locked();
    (
        overrides::parse(config.get("appOverrides")),
        config.dir().to_owned(),
    )
}

/// Every app, hidden ones too, as the panels show them: the pinned ones, then the added ones, each with the person's name and picture
/// when there is one. An added app never replaces a pinned one, even of the same program.
pub fn all(state: &AppState) -> Vec<App> {
    // the config is read and let go before the list: the other way round could wait on each other forever
    let (own, data_dir) = overrides_of(state);
    let mut list = originals(state);
    for app in &mut list {
        let Some(found) = own.get(&app.id) else {
            continue;
        };
        if let Some(name) = &found.name {
            app.name.clone_from(name);
        }
        if let Some(hash) = &found.icon {
            if own_icon(&data_dir, &app.id).is_file() {
                app.has_icon = true;
                app.icon_version = hash.chars().take(8).collect();
            }
        }
    }
    list
}

/// The apps of the Apps page (hidden ones left out).
pub fn visible(state: &AppState) -> Vec<App> {
    let hidden = hidden(state);
    let mut list = all(state);
    list.retain(|app| !hidden.contains(&app.id));
    list
}

/// Reads `customApps` and makes sure each has its shortcut and icon. Returns whether the list changed.
pub async fn sync_custom(state: &Arc<AppState>) -> bool {
    let Some(taskbar) = state.platform.taskbar.clone() else {
        return false;
    };
    // one look at a time: an older one finishing last must not undo a newer one
    let _one = state.custom_sync.lock().await;
    let (listed, data_dir) = {
        let config = state.config.locked();
        let (listed, left_out) = custom::parse(config.get("customApps"));
        if left_out > 0 {
            tracing::warn!(
                "{left_out} entries of customApps in config.json are not valid and were left out"
            );
        }
        (listed, config.dir().to_owned())
    };
    let icon_dir = state.icon_dir();
    let made = tokio::task::spawn_blocking(move || {
        listed
            .into_iter()
            .map(|app| {
                let lnk = shortcut_of(&data_dir, &app.id);
                let icon = icon_dir.join(format!("{}.png", app.id));
                let adopted = taskbar.adopt(&app, &lnk, &icon).unwrap_or_else(|problem| {
                    // the id, never the path: the log goes into `ssd diagnose`
                    tracing::warn!(id = app.id, "could not prepare an added app: {problem}");
                    Adopted::default()
                });
                Added {
                    app,
                    adopted,
                    lnk: lnk.to_string_lossy().into_owned(),
                }
            })
            .collect::<Vec<_>>()
    })
    .await;
    let Ok(made) = made else {
        return false;
    };
    let mut apps = state.apps.locked();
    let changed = apps.custom != made;
    if changed {
        apps.custom = made;
        apps.rev += 1;
    }
    changed
}

/// The list from the last run, at once (empty on the very first start).
pub fn load_cached(state: &AppState) {
    if let Some(cache) = read_cache(&state.cache_file()) {
        let mut apps = state.apps.locked();
        apps.items = cache.items;
        apps.signature = cache.signature;
    }
}

/// Brings the list up to date. Without `force` and with an unchanged folder it does nothing. Returns whether the list changed.
pub async fn refresh(state: &Arc<AppState>, force: bool) -> Result<bool, String> {
    let Some(taskbar) = state.platform.taskbar.clone() else {
        return Ok(false);
    };
    // the added apps are looked at every time: their files change without the pinned folder changing
    let added = sync_custom(state).await;
    let signature = taskbar
        .folder()
        .map_or_else(|| "none".to_owned(), |dir| folder_signature(&dir));
    if !force {
        let current = state.apps.locked();
        if !current.items.is_empty() && current.signature == signature {
            return Ok(added);
        }
    }
    let icon_dir = state.icon_dir();
    let items = tokio::task::spawn_blocking(move || taskbar.read(&icon_dir))
        .await
        .map_err(|e| e.to_string())?
        .map_err(|e| e.to_string())?;
    let changed = {
        let mut apps = state.apps.locked();
        let changed = apps.items != items;
        apps.items = items.clone();
        apps.signature = signature.clone();
        if changed {
            apps.rev += 1;
        }
        changed
    };
    if let Err(problem) = write_cache(&state.cache_file(), &Cache { signature, items }) {
        tracing::warn!(
            "could not save the apps cache (the next start reads the taskbar again): {problem}"
        );
    }
    Ok(changed || added)
}

pub fn list(state: &AppState) -> Response {
    let apps: Vec<Value> = visible(state).iter().map(|a| json!({ "id": a.id, "name": a.name, "hasIcon": a.has_icon, "iconVersion": a.icon_version })).collect();
    crate::json(StatusCode::OK, json!({ "host": state.host, "apps": apps }))
}

/// The icon of any taskbar app (hidden ones too: the editor lists them all). The URL carries `?v=<icon version>`, so a cached copy is never stale.
pub async fn icon(state: &AppState, id: &str) -> Response {
    let known = all(state)
        .into_iter()
        .find(|app| app.id == id && app.has_icon);
    let Some(app) = known else {
        return error_json(StatusCode::NOT_FOUND, "not found");
    };
    // the person's picture, else the one Windows gave
    let (own, data_dir) = overrides_of(state);
    let own = match own.get(&app.id).and_then(|found| found.icon.as_ref()) {
        Some(_) => tokio::fs::read(own_icon(&data_dir, &app.id)).await.ok(),
        None => None,
    };
    let read = match own {
        Some(bytes) => Ok(bytes),
        None => tokio::fs::read(state.icon_dir().join(format!("{}.png", app.id))).await,
    };
    let Ok(bytes) = read else {
        return error_json(StatusCode::NOT_FOUND, "not found");
    };
    let mut response = Response::new(Body::from(bytes));
    response
        .headers_mut()
        .insert(header::CONTENT_TYPE, HeaderValue::from_static("image/png"));
    response.headers_mut().insert(
        header::CACHE_CONTROL,
        HeaderValue::from_static("max-age=31536000, immutable"),
    );
    with_security(response)
}

pub async fn refresh_route(state: &Arc<AppState>) -> Response {
    match refresh(state, true).await {
        Ok(_) => crate::json(StatusCode::OK, json!({ "count": visible(state).len() })),
        Err(problem) => error_json(StatusCode::INTERNAL_SERVER_ERROR, &problem),
    }
}

pub(crate) fn routes() -> axum::Router<Arc<AppState>> {
    use crate::routes::not_found;
    use axum::routing::{get, post};
    axum::Router::new()
        .route("/api/apps", get(apps_list).fallback(not_found))
        .route("/api/refresh", post(apps_refresh).fallback(not_found))
        .route("/api/icon/{*id}", get(app_icon).fallback(not_found))
}

async fn apps_list(call: crate::routes::Call) -> Response {
    if call.state.platform.taskbar.is_none() {
        return crate::routes::not_found().await;
    }
    list(&call.state)
}

async fn apps_refresh(call: crate::routes::Call) -> Response {
    if call.state.platform.taskbar.is_none() {
        return crate::routes::not_found().await;
    }
    refresh_route(&call.state).await
}

async fn app_icon(call: crate::routes::Call) -> Response {
    if call.state.platform.taskbar.is_none() {
        return crate::routes::not_found().await;
    }
    let id = call.path.strip_prefix("/api/icon/").unwrap_or_default();
    icon(&call.state, id).await
}
