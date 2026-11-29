//! `/api/manager/apps`: the manager lists the apps, adds a program, changes it and removes it, and gives any app a name or a picture of
//! the person's own. The access rules are in `access::guard` (this PC only, the manager's key); what may be kept, in `ssd_core::custom`
//! and `ssd_core::overrides`. These are the only answers that carry file paths.
#![allow(clippy::result_large_err)] // the Err of a route step is the whole HTTP answer to send
use std::path::Path;
use std::sync::Arc;

use axum::http::StatusCode;
use axum::response::Response;
use axum::routing::{get, post};
use axum::Router;
use serde_json::{json, Map, Value};
use ssd_core::config::Config;
use ssd_core::custom::{self, CustomApp, Refusal, MAX_APPS};
use ssd_core::macros::macro_list;
use ssd_core::overrides::{is_icon, MAX_ICON_BYTES};
use ssd_core::ports::TaskbarPort;
use ssd_core::sha1::sha1_hex;
use ssd_core::sync::Locked;

use crate::routes::{error, not_found, Call};
use crate::{apps, json, AppState};

/// A refusal with the word the manager explains it by.
fn refused(why: Refusal) -> Response {
    let status = if why == Refusal::Duplicate {
        StatusCode::CONFLICT
    } else {
        StatusCode::BAD_REQUEST
    };
    json(
        status,
        json!({ "error": why.message(), "reason": why.reason() }),
    )
}

fn conflict(reason: &str, message: &str, macros: Vec<String>) -> Response {
    let mut body = json!({ "error": message, "reason": reason });
    if !macros.is_empty() {
        body["macros"] = json!(macros);
    }
    json(StatusCode::CONFLICT, body)
}

fn taskbar_of(state: &AppState) -> Result<Arc<dyn TaskbarPort>, Response> {
    state
        .platform
        .taskbar
        .clone()
        .ok_or_else(|| error(StatusCode::NOT_FOUND, "not found"))
}

fn object(body: &[u8]) -> Result<Map<String, Value>, Response> {
    match serde_json::from_slice(body) {
        Ok(Value::Object(map)) => Ok(map),
        _ => Err(error(StatusCode::BAD_REQUEST, "invalid JSON")),
    }
}

/// A text field that may be left out; any other kind of value is the field's refusal.
fn field<'a>(
    request: &'a Map<String, Value>,
    key: &str,
    why: Refusal,
) -> Result<Option<&'a str>, Response> {
    match request.get(key) {
        None => Ok(None),
        Some(value) => value.as_str().map(Some).ok_or_else(|| refused(why)),
    }
}

/// Windows takes either slash; the shortcut is made with its own.
fn windows_slashes(path: &str) -> String {
    if path.as_bytes().get(1) == Some(&b':') {
        path.replace('/', "\\")
    } else {
        path.to_owned()
    }
}

/// Asks the PC about a path, away from the threads that answer requests.
async fn inspect(taskbar: &Arc<dyn TaskbarPort>, path: &str, folder: bool) -> Result<(), Refusal> {
    let (taskbar, path) = (taskbar.clone(), path.to_owned());
    tokio::task::spawn_blocking(move || taskbar.inspect(&path, folder))
        .await
        .unwrap_or(Err(Refusal::Missing))
}

/// The start folder as it is kept: empty, or a folder of this PC.
async fn folder_of(taskbar: &Arc<dyn TaskbarPort>, text: &str) -> Result<String, Response> {
    let folder = windows_slashes(text.trim());
    if folder.is_empty() {
        return Ok(folder);
    }
    if custom::check_path_text(&folder).is_err() || inspect(taskbar, &folder, true).await.is_err() {
        return Err(refused(Refusal::Folder));
    }
    Ok(folder)
}

/// The entries as they are in the file, broken ones included: changing one app never throws another away.
fn entries(config: &Config) -> Vec<Value> {
    config
        .get("customApps")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default()
}

fn write(config: &mut Config, patch: Map<String, Value>) -> Result<(), Response> {
    config.update(&patch).map_err(|problem| {
        tracing::warn!("could not save the added apps: {problem}");
        error(
            StatusCode::INTERNAL_SERVER_ERROR,
            "the change could not be saved on the PC",
        )
    })
}

/// Brings the list in memory up to date and tells the panels.
async fn publish(state: &Arc<AppState>) {
    apps::sync_custom(state).await;
    crate::hooks::reload_panels(state);
}

async fn list(call: Call) -> Response {
    let state = &call.state;
    if state.platform.taskbar.is_none() {
        return not_found().await;
    }
    let hidden = apps::hidden(state);
    let added = state.apps.locked().custom.clone();
    let (own, _) = apps::overrides_of(state);
    let originals = apps::originals(state);
    let apps: Vec<Value> = apps::all(state)
        .iter()
        .map(|app| {
            let mine = own.get(&app.id).cloned().unwrap_or_default();
            let original = originals
                .iter()
                .find(|original| original.id == app.id)
                .map_or(app.name.as_str(), |original| original.name.as_str());
            let mut entry = json!({
                "id": app.id, "name": app.name, "source": "taskbar", "hidden": hidden.contains(&app.id),
                "hasIcon": app.has_icon, "iconVersion": app.icon_version, "missing": apps::is_missing(app),
                "originalName": original, "renamed": mine.name.is_some(), "ownIcon": mine.icon.is_some(),
            });
            if let Some(own) = added.iter().find(|own| own.app.id == app.id) {
                entry["source"] = json!("custom");
                entry["path"] = json!(own.app.path);
                entry["args"] = json!(own.app.args);
                entry["cwd"] = json!(own.app.cwd);
            }
            entry
        })
        .collect();
    json(StatusCode::OK, json!({ "apps": apps }))
}

async fn add(call: Call) -> Response {
    add_app(&call.state, &call.body)
        .await
        .unwrap_or_else(|response| response)
}

async fn add_app(state: &Arc<AppState>, body: &[u8]) -> Result<Response, Response> {
    let taskbar = taskbar_of(state)?;
    let request = object(body)?;
    let path = field(&request, "path", Refusal::Path)?.ok_or_else(|| refused(Refusal::Path))?;
    let path = windows_slashes(path.trim());
    custom::check_path_text(&path).map_err(refused)?;
    custom::check_extension(&path).map_err(refused)?;
    let name = match field(&request, "name", Refusal::Name)? {
        Some(name) => custom::check_name(name).map_err(refused)?,
        None => custom::default_name(&path),
    };
    let args = field(&request, "args", Refusal::Args)?.unwrap_or_default();
    let args = custom::check_args(args).map_err(refused)?;
    inspect(&taskbar, &path, false).await.map_err(refused)?;
    let cwd = field(&request, "cwd", Refusal::Folder)?.unwrap_or_default();
    let cwd = folder_of(&taskbar, cwd).await?;

    let app = CustomApp {
        id: custom::new_id(),
        name,
        path,
        args,
        cwd,
    };
    {
        // one lock from the checks to the write, or two requests could both pass them
        let mut config = state.config.locked();
        let (kept, _) = custom::parse(config.get("customApps"));
        if kept
            .iter()
            .any(|other| custom::same_app(other, &app.path, &app.args))
        {
            return Err(refused(Refusal::Duplicate));
        }
        if kept.len() >= MAX_APPS {
            return Err(refused(Refusal::Limit));
        }
        let mut list = entries(&config);
        list.push(json!(app));
        let mut patch = Map::new();
        patch.insert("customApps".into(), Value::Array(list));
        write(&mut config, patch)?;
    }
    publish(state).await;
    Ok(json(StatusCode::OK, json!({ "id": app.id })))
}

/// The added app of this id, or the answer that says why there is nothing to change.
fn added(state: &AppState, config: &Config, id: &str) -> Result<CustomApp, Response> {
    let (kept, _) = custom::parse(config.get("customApps"));
    if let Some(app) = kept.into_iter().find(|app| app.id == id) {
        return Ok(app);
    }
    if state.apps.locked().items.iter().any(|item| item.id == id) {
        return Err(conflict(
            "taskbar",
            "an app pinned to the taskbar can only be hidden",
            Vec::new(),
        ));
    }
    Err(error(StatusCode::NOT_FOUND, "unknown app"))
}

fn id_of(call: &Call) -> &str {
    call.path
        .strip_prefix("/api/manager/apps/")
        .unwrap_or_default()
}

async fn change(call: Call) -> Response {
    change_app(&call.state, id_of(&call), &call.body)
        .await
        .unwrap_or_else(|response| response)
}

async fn change_app(state: &Arc<AppState>, id: &str, body: &[u8]) -> Result<Response, Response> {
    let taskbar = taskbar_of(state)?;
    added(state, &state.config.locked(), id)?;
    let request = object(body)?;
    let name = field(&request, "name", Refusal::Name)?
        .map(|name| custom::check_name(name).map_err(refused))
        .transpose()?;
    let args = field(&request, "args", Refusal::Args)?
        .map(|args| custom::check_args(args).map_err(refused))
        .transpose()?;
    let cwd = match field(&request, "cwd", Refusal::Folder)? {
        Some(cwd) => Some(folder_of(&taskbar, cwd).await?),
        None => None,
    };
    {
        let mut config = state.config.locked();
        let app = added(state, &config, id)?;
        let new_args = args.as_deref().unwrap_or(&app.args);
        let (kept, _) = custom::parse(config.get("customApps"));
        if kept
            .iter()
            .any(|other| other.id != id && custom::same_app(other, &app.path, new_args))
        {
            return Err(refused(Refusal::Duplicate));
        }
        let mut list = entries(&config);
        // the first entry with this id is the one in use
        if let Some(Value::Object(entry)) = list
            .iter_mut()
            .find(|entry| entry["id"] == id && custom::parse(Some(&json!([entry]))).0.len() == 1)
        {
            for (key, value) in [("name", name), ("args", args.clone()), ("cwd", cwd)] {
                if let Some(value) = value {
                    entry.insert(key.into(), Value::String(value));
                }
            }
        }
        let mut patch = Map::new();
        patch.insert("customApps".into(), Value::Array(list));
        write(&mut config, patch)?;
    }
    publish(state).await;
    Ok(json(StatusCode::OK, json!({ "ok": true })))
}

/// The names of the macros that open or place this app.
fn macros_using(config: &Config, id: &str) -> Vec<String> {
    macro_list(config.get("macros"))
        .iter()
        .filter(|found| {
            found
                .get("steps")
                .and_then(Value::as_array)
                .is_some_and(|steps| steps.iter().any(|step| step["app"] == id))
        })
        .filter_map(|found| {
            found
                .get("label")
                .and_then(Value::as_str)
                .map(str::to_owned)
        })
        .collect()
}

/// A list of the config without what `keep` refuses.
fn without(list: Option<&Value>, keep: impl Fn(&Value) -> bool) -> Value {
    Value::Array(
        list.and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter(|value| keep(value))
            .cloned()
            .collect(),
    )
}

async fn remove(call: Call) -> Response {
    remove_app(&call.state, id_of(&call))
        .await
        .unwrap_or_else(|response| response)
}

async fn remove_app(state: &Arc<AppState>, id: &str) -> Result<Response, Response> {
    taskbar_of(state)?;
    let folder = {
        let mut config = state.config.locked();
        added(state, &config, id)?;
        let used = macros_using(&config, id);
        if !used.is_empty() {
            return Err(conflict("in-use", "macros use this app", used));
        }
        let key = format!("a:{id}");
        let mut patch = Map::new();
        patch.insert(
            "customApps".into(),
            without(config.get("customApps"), |entry| entry["id"] != id),
        );
        patch.insert(
            "hidden".into(),
            without(config.get("hidden"), |hidden| hidden != id),
        );
        if let Some(Value::Object(order)) = config.get("tileOrder") {
            let order: Map<String, Value> = order
                .iter()
                .map(|(page, keys)| (page.clone(), without(Some(keys), |k| k != key.as_str())))
                .collect();
            patch.insert("tileOrder".into(), Value::Object(order));
        }
        if let Some(Value::Object(own)) = config.get("appOverrides") {
            let mut own = own.clone();
            own.remove(id);
            patch.insert("appOverrides".into(), Value::Object(own));
        }
        write(&mut config, patch)?;
        config.dir().to_owned()
    };
    // what was made for it; a file that cannot be removed is left behind, unused
    for file in [
        apps::shortcut_of(&folder, id),
        Path::new(&folder).join("icons").join(format!("{id}.png")),
        apps::own_icon(&folder, id),
    ] {
        let _ = std::fs::remove_file(file);
    }
    publish(state).await;
    Ok(json(StatusCode::OK, json!({ "ok": true })))
}

// ---- a name and a picture of the person's own ---------------------------------------------------------------------------------------

/// Sets (`Some`) or takes away (`None`) one field of an app's override; an entry left with nothing goes.
fn set_override(
    config: &mut Config,
    id: &str,
    key: &str,
    value: Option<String>,
) -> Result<(), Response> {
    let mut all = config
        .get("appOverrides")
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default();
    let mut entry = all
        .get(id)
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default();
    match value {
        Some(value) => entry.insert(key.into(), Value::String(value)),
        None => entry.remove(key),
    };
    if entry.is_empty() {
        all.remove(id);
    } else {
        all.insert(id.into(), Value::Object(entry));
    }
    let mut patch = Map::new();
    patch.insert("appOverrides".into(), Value::Object(all));
    write(config, patch)
}

/// The app named in `/api/manager/apps/{id}/…`, when there is one.
fn known(call: &Call, field: &str) -> Result<String, Response> {
    taskbar_of(&call.state)?;
    let id = id_of(call)
        .strip_suffix(field)
        .and_then(|id| id.strip_suffix('/'))
        .unwrap_or_default();
    apps::originals(&call.state)
        .iter()
        .find(|app| app.id == id)
        .map(|app| app.id.clone())
        .ok_or_else(|| error(StatusCode::NOT_FOUND, "unknown app"))
}

/// The list changed for the panels: their keys have another name or picture.
fn shown_again(state: &Arc<AppState>) -> Response {
    state.apps.locked().rev += 1;
    crate::hooks::reload_panels(state);
    json(StatusCode::OK, json!({ "ok": true }))
}

fn store_override(
    call: &Call,
    id: &str,
    key: &str,
    value: Option<String>,
) -> Result<Response, Response> {
    set_override(&mut call.state.config.locked(), id, key, value)?;
    Ok(shown_again(&call.state))
}

async fn rename(call: Call) -> Response {
    let done = || {
        let id = known(&call, "name")?;
        let request = object(&call.body)?;
        let name = field(&request, "name", Refusal::Name)?.ok_or_else(|| refused(Refusal::Name))?;
        let name = custom::check_name(name).map_err(refused)?;
        store_override(&call, &id, "name", Some(name))
    };
    done().unwrap_or_else(|response| response)
}

async fn original_name(call: Call) -> Response {
    known(&call, "name")
        .and_then(|id| store_override(&call, &id, "name", None))
        .unwrap_or_else(|response| response)
}

async fn picture(call: Call) -> Response {
    let done = || {
        let id = known(&call, "icon")?;
        if !is_icon(&call.body) {
            return Err(json(
                StatusCode::BAD_REQUEST,
                json!({ "error": "the picture is a whole PNG of up to 256x256 pixels and 256 KB", "reason": "icon" }),
            ));
        }
        let mut config = call.state.config.locked();
        let file = apps::own_icon(config.dir(), &id);
        // written beside and moved in: a panel never reads half a picture
        let written = file
            .parent()
            .map_or(Ok(()), std::fs::create_dir_all)
            .and_then(|()| {
                let temporary = file.with_extension("tmp");
                std::fs::write(&temporary, &call.body)?;
                std::fs::rename(&temporary, &file)
            });
        if let Err(problem) = written {
            tracing::warn!(id, "could not save the picture of an app: {problem}");
            return Err(error(
                StatusCode::INTERNAL_SERVER_ERROR,
                "the picture could not be saved on the PC",
            ));
        }
        set_override(&mut config, &id, "icon", Some(sha1_hex(&call.body)))?;
        drop(config);
        Ok(shown_again(&call.state))
    };
    done().unwrap_or_else(|response| response)
}

async fn original_picture(call: Call) -> Response {
    let done = || {
        let id = known(&call, "icon")?;
        let answer = store_override(&call, &id, "icon", None)?;
        let file = apps::own_icon(call.state.config.locked().dir(), &id);
        let _ = std::fs::remove_file(file);
        Ok(answer)
    };
    done().unwrap_or_else(|response: Response| response)
}

/// A picture may be over the limit by a little and still be answered with why; far over it is not read at all.
pub(crate) const ICON_BODY: usize = 2 * MAX_ICON_BYTES;

pub(crate) fn routes() -> Router<Arc<AppState>> {
    Router::new()
        .route("/api/manager/apps", get(list).post(add).fallback(not_found))
        .route(
            "/api/manager/apps/{id}",
            post(change).delete(remove).fallback(not_found),
        )
        .route(
            "/api/manager/apps/{id}/name",
            post(rename).delete(original_name).fallback(not_found),
        )
        .route(
            "/api/manager/apps/{id}/icon",
            post(picture).delete(original_picture).fallback(not_found),
        )
}
