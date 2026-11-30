//! The manager's side of the agent (`ssd-manager`): at every start a new key is written to `manager.key` in the data folder, readable by
//! whoever can already read the config there, and `/api/manager/*` answers only to it, on this PC's own port. Neither the pairing code nor
//! the webhook key opens these routes, and no phone reaches them: see `access::guard`.
use std::io::Write;
use std::net::IpAddr;
use std::path::Path;
use std::sync::Arc;

use axum::http::StatusCode;
use axum::response::Response;
use axum::routing::{get, post};
use axum::Router;
use serde_json::{json, Map, Value};
use ssd_core::sections;
use ssd_core::sync::Locked;

use crate::routes::{changed_meanwhile, error, not_found, revision_asked, Call};
use crate::AppState;

pub(crate) const KEY_HEADER: &str = "x-manager-key";
pub(crate) const KEY_FILE: &str = "manager.key";

/// Writes the key beside the file and moves it in: the manager never reads half of one.
fn write_key(dir: &Path, key: &str) -> std::io::Result<()> {
    let temporary = dir.join("manager.key.tmp");
    let mut file = std::fs::File::create(&temporary)?;
    file.write_all(key.as_bytes())?;
    drop(file);
    std::fs::rename(&temporary, dir.join(KEY_FILE))
}

impl AppState {
    /// A new key (256 bits), in the file and in memory; the one before stops working. Called once the agent has its port, so that a second
    /// copy that fails to start does not replace the key of the one that is running.
    pub fn new_manager_key(&self) -> std::io::Result<()> {
        let dir = self.config.locked().dir().to_owned();
        let key = ssd_core::random::hex(32);
        *self.manager_key.locked() = None;
        write_key(&dir, &key)?;
        *self.manager_key.locked() = Some(key);
        Ok(())
    }

    pub(crate) fn is_manager_key(&self, candidate: Option<&str>) -> bool {
        let key = self.manager_key.locked();
        matches!((key.as_deref(), candidate), (Some(key), Some(candidate)) if ssd_core::guard::safe_equal(candidate, key))
    }
}

/// Whether a request is from this PC to this PC: not through the HTTPS ports of the network, from a loopback address, to a loopback name.
pub(crate) fn is_local(secure: bool, ip: IpAddr, host: &str) -> bool {
    let name = host.rsplit_once(':').map_or(host, |(name, _)| name);
    !secure
        && ip.is_loopback()
        && (name == "127.0.0.1" || name == "[::1]" || name.eq_ignore_ascii_case("localhost"))
}

pub(crate) fn routes() -> Router<Arc<AppState>> {
    Router::new()
        .route("/api/manager/ping", get(ping).fallback(not_found))
        .route(
            "/api/manager/sections",
            post(save_sections).fallback(not_found),
        )
}

async fn ping() -> Response {
    crate::json(StatusCode::OK, json!({ "ok": true }))
}

/// Which tabs the panel shows and in what order.
async fn save_sections(call: Call) -> Response {
    let state = &call.state;
    let Ok(Value::Object(request)) = serde_json::from_slice::<Value>(&call.body) else {
        return error(StatusCode::BAD_REQUEST, "invalid JSON");
    };
    let Some(chosen) = request.get("sections").and_then(sections::check) else {
        return error(
            StatusCode::BAD_REQUEST,
            "the tabs are a list of apps, windows, sound, pc and power, each once, with apps",
        );
    };
    let seen = match revision_asked(&request) {
        Ok(seen) => seen,
        Err(response) => return response,
    };
    // without its page nobody on the phone could see the countdown or cancel it
    if !chosen.contains(&"power") && crate::powerroutes::scheduled_now(state).is_some() {
        return crate::json(
            StatusCode::CONFLICT,
            json!({ "error": "a power action is scheduled: cancel it before hiding the Energia tab", "reason": "scheduled" }),
        );
    }
    let mut config = state.config.locked();
    if seen.is_some_and(|seen| seen != config.revision("sections")) {
        return changed_meanwhile();
    }
    let mut patch = Map::new();
    patch.insert("sections".into(), json!(chosen));
    if let Err(problem) = config.update(&patch) {
        tracing::warn!("could not save the tabs: {problem}");
        return error(
            StatusCode::INTERNAL_SERVER_ERROR,
            "the change could not be saved on the PC",
        );
    }
    let revision = config.revision("sections");
    drop(config);
    crate::hooks::reload_panels(state);
    crate::json(
        StatusCode::OK,
        json!({ "sections": chosen, "revision": revision }),
    )
}
