//! The request flow and the routes, called through the router with fakes of the PC (no socket).
use std::net::SocketAddr;

use axum::extract::{ConnectInfo, Request};

use super::*;
use tower::ServiceExt;

fn app() -> (Router, PathBuf) {
    app_with(None)
}

fn app_with(audio: Option<Arc<dyn AudioPort>>) -> (Router, PathBuf) {
    app_on(Platform {
        audio,
        media: None,
        input: None,
        taskbar: None,
        windows: None,
        power: None,
        monitor: None,
        notifications: None,
        vcam: None,
        clock: None,
    })
}

fn app_on(platform: Platform) -> (Router, PathBuf) {
    app_configured(platform, r#"{"token":"tok"}"#)
}

fn app_configured(platform: Platform, config_json: &str) -> (Router, PathBuf) {
    static NEXT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    // one folder per test: they run in parallel and each writes its own config.json
    let dir = std::env::temp_dir().join(format!(
        "ssd-api-web-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
    ));
    // Windows reuses process numbers: a folder left by an earlier run would bring its app cache into this one
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("index.html"), "<title>deck</title>").unwrap();
    std::fs::write(dir.join("pair.html"), "<title>pair</title>").unwrap();
    std::fs::write(dir.join("app.js"), "1").unwrap();
    std::fs::write(dir.join("manifest.webmanifest"), "{}").unwrap();
    let config_dir = dir.join("data");
    std::fs::create_dir_all(&config_dir).unwrap();
    std::fs::write(config_dir.join("config.json"), config_json).unwrap();
    let config = Config::load(&config_dir).unwrap();
    (
        router(AppState::new(config, "PC", dir.clone(), platform)),
        dir,
    )
}

async fn call(app: &Router, method: &str, uri: &str, headers: &[(&str, &str)]) -> Response {
    let mut builder = Request::builder()
        .method(method)
        .uri(uri)
        .header("host", "127.0.0.1:7878");
    for (k, v) in headers {
        builder = builder.header(*k, *v);
    }
    app.clone()
        .oneshot(builder.body(Body::empty()).unwrap())
        .await
        .unwrap()
}

#[tokio::test]
async fn a_stranger_host_is_421_and_a_missing_token_is_401() {
    let (app, _) = app();
    let mut request = Request::builder()
        .uri("/api/x")
        .header("host", "evil.example.com")
        .body(Body::empty())
        .unwrap();
    request
        .extensions_mut()
        .insert(ConnectInfo(SocketAddr::from(([10, 0, 0, 9], 1))));
    assert_eq!(
        app.clone().oneshot(request).await.unwrap().status(),
        StatusCode::MISDIRECTED_REQUEST
    );
    assert_eq!(
        call(&app, "GET", "/api/x", &[]).await.status(),
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(
        call(&app, "GET", "/index.html", &[]).await.status(),
        StatusCode::UNAUTHORIZED
    );
}

#[tokio::test]
async fn a_browser_without_a_token_gets_the_pairing_page_and_the_manifest_is_public() {
    let (app, _) = app();
    let page = call(&app, "GET", "/", &[("accept", "text/html")]).await;
    assert_eq!(page.status(), StatusCode::OK);
    assert_eq!(
        call(&app, "GET", "/manifest.webmanifest", &[])
            .await
            .status(),
        StatusCode::OK
    );
    let wrong = call(&app, "GET", "/?token=nope", &[("accept", "text/html")]).await;
    assert_eq!(wrong.status(), StatusCode::FOUND);
    assert_eq!(wrong.headers()["location"], "/?error=1");
}

#[tokio::test]
async fn the_pairing_link_sets_the_cookie_and_the_cookie_then_opens_the_interface() {
    let (app, _) = app();
    let paired = call(&app, "GET", "/?token=tok", &[("accept", "text/html")]).await;
    assert_eq!(paired.status(), StatusCode::FOUND);
    assert_eq!(paired.headers()["location"], "/");
    let cookie = paired.headers()["set-cookie"].to_str().unwrap().to_owned();
    assert!(
        cookie.contains("ssd_token=tok")
            && cookie.contains("HttpOnly")
            && cookie.contains("SameSite=Lax")
    );
    let home = call(&app, "GET", "/", &[("cookie", "ssd_token=tok")]).await;
    assert_eq!(home.status(), StatusCode::OK);
    assert_eq!(home.headers()["x-frame-options"], "DENY");
    assert!(home.headers().contains_key("etag"));
}

#[tokio::test]
async fn an_unchanged_file_answers_304_and_paths_cannot_leave_the_folder() {
    let (app, _) = app();
    let auth = [("x-token", "tok")];
    let first = call(&app, "GET", "/app.js", &auth).await;
    let etag = first.headers()["etag"].to_str().unwrap().to_owned();
    let second = call(
        &app,
        "GET",
        "/app.js",
        &[("x-token", "tok"), ("if-none-match", &etag)],
    )
    .await;
    assert_eq!(second.status(), StatusCode::NOT_MODIFIED);
    for bad in [
        "/..%2f..%2fCargo.toml",
        "/%2e%2e/Cargo.toml",
        "/..%5c..%5cCargo.toml",
        "/nope.js",
        "/data.json",
    ] {
        assert_eq!(
            call(&app, "GET", bad, &auth).await.status(),
            StatusCode::NOT_FOUND,
            "{bad}"
        );
    }
}

#[tokio::test]
async fn a_post_from_another_origin_is_refused_and_an_unknown_route_is_404() {
    let (app, _) = app();
    let refused = call(
        &app,
        "POST",
        "/api/launch/x",
        &[("x-token", "tok"), ("origin", "https://evil.example.com")],
    )
    .await;
    assert_eq!(refused.status(), StatusCode::FORBIDDEN);
    assert_eq!(
        call(&app, "GET", "/api/not-a-route", &[("x-token", "tok")])
            .await
            .status(),
        StatusCode::NOT_FOUND
    );
}

#[tokio::test]
async fn ten_wrong_tokens_lock_the_address_out() {
    let (app, _) = app();
    for _ in 0..10 {
        assert_eq!(
            call(&app, "GET", "/api/x", &[("x-token", "bad")])
                .await
                .status(),
            StatusCode::UNAUTHORIZED
        );
    }
    assert_eq!(
        call(&app, "GET", "/api/x", &[("x-token", "tok")])
            .await
            .status(),
        StatusCode::TOO_MANY_REQUESTS
    );
}

async fn body_of(response: Response) -> serde_json::Value {
    let bytes = axum::body::to_bytes(response.into_body(), 1 << 20)
        .await
        .unwrap();
    serde_json::from_slice(&bytes).unwrap()
}

async fn post(app: &Router, uri: &str, body: &str) -> Response {
    let request = Request::builder()
        .method("POST")
        .uri(uri)
        .header("host", "127.0.0.1:7878")
        .header("x-token", "tok")
        .body(Body::from(body.to_owned()))
        .unwrap();
    app.clone().oneshot(request).await.unwrap()
}

#[tokio::test]
async fn pair_code_and_layout_are_answered_here() {
    let (app, _) = app();
    let auth = [("x-token", "tok")];
    let code = body_of(call(&app, "GET", "/api/pair-code", &auth).await).await;
    assert_eq!(code, serde_json::json!({ "code": "tok" }));
    let layout = body_of(call(&app, "GET", "/api/layout", &auth).await).await;
    assert_eq!(
        (&layout["apps"], &layout["shortcuts"]),
        (&serde_json::json!([]), &serde_json::json!([]))
    );
    assert!(layout["revisions"]["apps"].is_u64());

    let saved = post(
        &app,
        "/api/layout",
        r#"{"page":"apps","order":["a:one","s:two","a:one"]}"#,
    )
    .await;
    assert_eq!(saved.status(), StatusCode::OK);
    let saved = body_of(saved).await;
    assert_eq!(saved["apps"], serde_json::json!(["a:one", "s:two"]));
    assert_eq!(saved["shortcuts"], serde_json::json!([]));
    assert_ne!(saved["revisions"]["apps"], layout["revisions"]["apps"]);
    let again = body_of(call(&app, "GET", "/api/layout", &auth).await).await;
    assert_eq!(again["apps"], serde_json::json!(["a:one", "s:two"]));
}

#[tokio::test]
async fn a_bad_layout_is_a_400_and_a_huge_one_is_refused() {
    let (app, _) = app();
    for bad in [
        r#"{"page":"power","order":[]}"#,
        r#"{"page":"apps","order":"x"}"#,
        r#"{"page":"apps","order":["nope"]}"#,
        "{ nope",
    ] {
        assert_eq!(
            post(&app, "/api/layout", bad).await.status(),
            StatusCode::BAD_REQUEST,
            "{bad}"
        );
    }
    let huge = format!(
        r#"{{"page":"apps","order":[],"pad":"{}"}}"#,
        "x".repeat(70_000)
    );
    assert_eq!(
        post(&app, "/api/layout", &huge).await.status(),
        StatusCode::PAYLOAD_TOO_LARGE
    );
}

#[tokio::test]
async fn audio_routes_are_404_without_an_audio_port() {
    let (app, _) = app();
    assert_eq!(
        call(&app, "GET", "/api/volume", &[("x-token", "tok")])
            .await
            .status(),
        StatusCode::NOT_FOUND
    );
}

#[tokio::test]
async fn volume_mic_and_the_mixer_work_through_the_audio_port() {
    let (app, _) = app_with(Some(Arc::new(ssd_core::ports::FakeAudio::default())));
    let auth = [("x-token", "tok")];
    assert_eq!(
        body_of(call(&app, "GET", "/api/volume", &auth).await).await,
        serde_json::json!({ "level": 30, "muted": false })
    );
    let set = post(&app, "/api/volume", r#"{"level":"41.6","muted":"toggle"}"#).await;
    assert_eq!(
        body_of(set).await,
        serde_json::json!({ "level": 42, "muted": true })
    );
    let loud = post(&app, "/api/volume", r#"{"level":500}"#).await;
    assert_eq!(
        body_of(loud).await,
        serde_json::json!({ "level": 100, "muted": false })
    );
    assert_eq!(
        post(&app, "/api/volume", r#"{"level":"abc"}"#)
            .await
            .status(),
        StatusCode::BAD_REQUEST
    );

    assert_eq!(
        body_of(post(&app, "/api/mic", r#"{"muted":"toggle"}"#).await).await,
        serde_json::json!({ "available": true, "muted": true })
    );
    assert_eq!(
        post(&app, "/api/mic", r#"{"muted":"yes"}"#).await.status(),
        StatusCode::BAD_REQUEST
    );

    let audio = body_of(call(&app, "GET", "/api/audio", &auth).await).await;
    assert_eq!(audio["playback"][0]["id"], "out1");
    assert_eq!(audio["sessions"][0]["system"], true);

    assert_eq!(
        post(&app, "/api/audio/default", r#"{"id":"out2"}"#)
            .await
            .status(),
        StatusCode::OK
    );
    assert_eq!(
        post(&app, "/api/audio/default", r#"{"id":"nope"}"#)
            .await
            .status(),
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        post(
            &app,
            "/api/audio/device",
            r#"{"id":"in1","level":10,"muted":true}"#
        )
        .await
        .status(),
        StatusCode::OK
    );
    let after = body_of(call(&app, "GET", "/api/audio", &auth).await).await;
    assert_eq!(after["playback"][1]["default"], true);
    assert_eq!(after["capture"][0]["level"], 10);
    assert_eq!(after["capture"][0]["muted"], true);

    assert_eq!(
        post(
            &app,
            "/api/audio/session",
            r#"{"pid":11,"level":20,"muted":true}"#
        )
        .await
        .status(),
        StatusCode::OK
    );
    for bad in [r#"{"pid":-1}"#, r#"{"pid":1.5}"#, r#"{}"#] {
        assert_eq!(
            post(&app, "/api/audio/session", bad).await.status(),
            StatusCode::BAD_REQUEST,
            "{bad}"
        );
    }
    let sessions = body_of(call(&app, "GET", "/api/audio", &auth).await).await;
    assert_eq!(sessions["sessions"][1]["level"], 20);
    assert_eq!(sessions["sessions"][1]["muted"], true);
}

#[tokio::test]
async fn now_playing_state_control_and_art_work_through_the_media_port() {
    let (app, _) = app_on(Platform {
        audio: None,
        media: Some(Arc::new(ssd_core::ports::FakeMedia::default())),
        input: None,
        taskbar: None,
        windows: None,
        power: None,
        monitor: None,
        notifications: None,
        vcam: None,
        clock: None,
    });
    let auth = [("x-token", "tok")];
    let media = body_of(call(&app, "GET", "/api/media", &auth).await).await;
    assert_eq!(media["current"], "s1");
    assert_eq!(media["sessions"][0]["canSeek"], true);
    assert_eq!(media["sessions"][0]["artKey"], "0123456789ab");

    let paused = post(
        &app,
        "/api/media/control",
        r#"{"session":"s1","action":"toggle"}"#,
    )
    .await;
    assert_eq!(
        body_of(paused).await,
        serde_json::json!({ "ok": true, "accepted": true })
    );
    let seek = post(
        &app,
        "/api/media/control",
        r#"{"session":"s1","action":"seek","position":"90"}"#,
    )
    .await;
    assert_eq!(seek.status(), StatusCode::OK);
    let after = body_of(call(&app, "GET", "/api/media", &auth).await).await;
    assert_eq!(after["sessions"][0]["status"], "paused");
    assert_eq!(after["sessions"][0]["position"], 90.0);
    for (bad, why) in [
        (r#"{"session":"","action":"play"}"#, "empty session"),
        (r#"{"action":"play"}"#, "no session"),
        (r#"{"session":"s1","action":"explode"}"#, "unknown action"),
        (
            r#"{"session":"s1","action":"seek"}"#,
            "seek needs a position",
        ),
        (
            r#"{"session":"s1","action":"seek","position":-1}"#,
            "negative",
        ),
        (
            r#"{"session":"s1","action":"seek","position":999999999}"#,
            "too far",
        ),
    ] {
        assert_eq!(
            post(&app, "/api/media/control", bad).await.status(),
            StatusCode::BAD_REQUEST,
            "{why}"
        );
    }

    let art = call(
        &app,
        "GET",
        "/api/media/art?session=s1&key=0123456789ab",
        &auth,
    )
    .await;
    assert_eq!(art.status(), StatusCode::OK);
    assert_eq!(art.headers()["content-type"], "image/png");
    assert_eq!(
        art.headers()["cache-control"],
        "max-age=31536000, immutable"
    );
    for bad in [
        "/api/media/art?session=s1&key=NOPE",
        "/api/media/art?key=0123456789ab",
    ] {
        assert_eq!(
            call(&app, "GET", bad, &auth).await.status(),
            StatusCode::BAD_REQUEST,
            "{bad}"
        );
    }
}

#[tokio::test]
async fn shortcuts_and_media_keys_press_the_right_virtual_keys() {
    let input = Arc::new(ssd_core::ports::FakeInput::default());
    let (app, _) = app_configured(
        Platform {
            audio: None,
            media: None,
            input: Some(input.clone()),
            taskbar: None,
            windows: None,
            power: None,
            monitor: None,
            notifications: None,
            vcam: None,
            clock: None,
        },
        r#"{"token":"tok","shortcuts":[{"id":"tm","label":"Gerenciador","keys":"ctrl+shift+esc"},{"keys":"alt+f4"},{"id":"bad","keys":"ctrl+nope"}]}"#,
    );
    let auth = [("x-token", "tok")];
    let list = body_of(call(&app, "GET", "/api/shortcuts", &auth).await).await;
    assert_eq!(
        list,
        serde_json::json!({ "shortcuts": [
            { "id": "tm", "label": "Gerenciador", "display": "Ctrl+Shift+Esc" },
            { "id": "shortcut-1", "label": "alt+f4", "display": "Alt+F4" }
        ] })
    );
    let pressed = post(&app, "/api/shortcut/tm", "").await;
    assert_eq!(
        body_of(pressed).await,
        serde_json::json!({ "ok": true, "label": "Gerenciador" })
    );
    assert_eq!(
        post(&app, "/api/shortcut/shortcut-1", "").await.status(),
        StatusCode::OK
    );
    assert_eq!(
        post(&app, "/api/shortcut/bad", "").await.status(),
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        post(&app, "/api/mediakey/playpause", "").await.status(),
        StatusCode::OK
    );
    assert_eq!(
        post(&app, "/api/mediakey/explode", "").await.status(),
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        input.pressed(),
        vec![vec![0x11, 0x10, 0x1b], vec![0x12, 0x73], vec![0xb3]]
    );
}

#[tokio::test]
async fn the_taskbar_apps_the_icons_and_the_hidden_ones() {
    let hidden_id = ssd_core::taskbar::id_of("02 Code.lnk");
    let (app, _) = app_configured(
        Platform {
            taskbar: Some(Arc::new(ssd_core::ports::FakeTaskbar::default())),
            ..Platform::default()
        },
        &format!(r#"{{"token":"tok","hidden":["{hidden_id}"]}}"#),
    );
    let auth = [("x-token", "tok")];
    // nothing is read until the first refresh (the agent does it in the background at start)
    let empty = body_of(call(&app, "GET", "/api/apps", &auth).await).await;
    assert_eq!(empty["apps"], serde_json::json!([]));

    let count = post(&app, "/api/refresh", "").await;
    assert_eq!(body_of(count).await, serde_json::json!({ "count": 2 }));
    let apps = body_of(call(&app, "GET", "/api/apps", &auth).await).await;
    assert_eq!(apps["host"], "PC");
    let names: Vec<&str> = apps["apps"]
        .as_array()
        .unwrap()
        .iter()
        .map(|a| a["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, ["Brave", "Terminal"]);
    assert_eq!(apps["apps"][0]["hasIcon"], true);
    assert_eq!(apps["apps"][0]["iconVersion"].as_str().unwrap().len(), 8);

    let brave = apps["apps"][0]["id"].as_str().unwrap().to_owned();
    let icon = call(&app, "GET", &format!("/api/icon/{brave}"), &auth).await;
    assert_eq!(icon.status(), StatusCode::OK);
    assert_eq!(icon.headers()["content-type"], "image/png");
    assert_eq!(
        icon.headers()["cache-control"],
        "max-age=31536000, immutable"
    );
    // a hidden app still has its icon (the editor lists every app)
    assert_eq!(
        call(&app, "GET", &format!("/api/icon/{hidden_id}"), &auth)
            .await
            .status(),
        StatusCode::OK
    );
    for bad in ["/api/icon/nope", "/api/icon/..%2f..%2fconfig", "/api/icon/"] {
        assert_eq!(
            call(&app, "GET", bad, &auth).await.status(),
            StatusCode::NOT_FOUND,
            "{bad}"
        );
    }
}

#[tokio::test]
async fn windows_screens_and_launching_an_app() {
    let windows = Arc::new(ssd_core::ports::FakeWindows::default());
    let taskbar = Arc::new(ssd_core::ports::FakeTaskbar::default());
    let (app, _) = app_on(Platform {
        windows: Some(windows.clone()),
        taskbar: Some(taskbar.clone()),
        ..Platform::default()
    });
    let auth = [("x-token", "tok")];
    post(&app, "/api/refresh", "").await;

    let listed = body_of(call(&app, "GET", "/api/windows", &auth).await).await;
    assert_eq!(listed["windows"][0]["app"], "Brave");
    assert!(listed["windows"][0]["appId"].is_string());
    assert_eq!(listed["windows"][1]["app"], "Notepad");
    assert!(listed["windows"][1]["appId"].is_null());

    let act = |body: &'static str| post(&app, "/api/windows/action", body);
    assert_eq!(
        act(r#"{"handle":101,"action":"minimize"}"#).await.status(),
        StatusCode::OK
    );
    assert_eq!(
        act(r#"{"handle":999,"action":"close"}"#).await.status(),
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        act(r#"{"handle":101,"action":"explode"}"#).await.status(),
        StatusCode::BAD_REQUEST
    );
    assert_eq!(
        act(r#"{"handle":-5,"action":"close"}"#).await.status(),
        StatusCode::BAD_REQUEST
    );
    assert_eq!(
        post(&app, "/api/windows/move", r#"{"handle":101,"monitor":1}"#)
            .await
            .status(),
        StatusCode::OK
    );
    assert_eq!(
        post(&app, "/api/windows/move", r#"{"handle":101,"monitor":16}"#)
            .await
            .status(),
        StatusCode::BAD_REQUEST
    );
    assert_eq!(
        post(
            &app,
            "/api/windows/place",
            r#"{"handle":102,"x":10.6,"y":"20"}"#
        )
        .await
        .status(),
        StatusCode::OK
    );
    assert_eq!(
        post(
            &app,
            "/api/windows/place",
            r#"{"handle":102,"x":1e9,"y":0}"#
        )
        .await
        .status(),
        StatusCode::BAD_REQUEST
    );
    assert_eq!(
        post(
            &app,
            "/api/windows/snap",
            r#"{"handle":102,"monitor":0,"zone":"left"}"#
        )
        .await
        .status(),
        StatusCode::OK
    );
    assert_eq!(
        post(
            &app,
            "/api/windows/snap",
            r#"{"handle":102,"monitor":0,"zone":"top"}"#
        )
        .await
        .status(),
        StatusCode::BAD_REQUEST
    );
    assert_eq!(
        windows.log(),
        [
            "Minimize 101",
            "move 101 1",
            "place 102 11,20",
            "snap 102 0 Left"
        ]
    );

    let screens = body_of(call(&app, "GET", "/api/screens", &auth).await).await;
    assert_eq!(screens["monitors"][0]["device"], "\\\\.\\DISPLAY1");
    assert_eq!(screens["monitors"][0]["brightness"], 60);
    let flat = body_of(call(&app, "GET", "/api/screens?brightness=0", &auth).await).await;
    assert!(flat["monitors"][1]["brightness"].is_null());
    assert_eq!(
        post(
            &app,
            "/api/screens/brightness",
            r#"{"device":"\\\\.\\DISPLAY2","level":"35"}"#
        )
        .await
        .status(),
        StatusCode::OK
    );
    assert_eq!(
        post(
            &app,
            "/api/screens/brightness",
            r#"{"device":"nope","level":35}"#
        )
        .await
        .status(),
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        post(&app, "/api/screens/off", "").await.status(),
        StatusCode::OK
    );
    assert_eq!(
        post(&app, "/api/screens/project", r#"{"mode":"first"}"#)
            .await
            .status(),
        StatusCode::BAD_REQUEST
    );
    assert_eq!(
        post(
            &app,
            "/api/screens/project",
            r#"{"mode":"first","confirm":true}"#
        )
        .await
        .status(),
        StatusCode::OK
    );
    assert_eq!(
        post(&app, "/api/screens/project", r#"{"mode":"extend"}"#)
            .await
            .status(),
        StatusCode::OK
    );
    assert_eq!(
        post(&app, "/api/screens/project", r#"{"mode":"sideways"}"#)
            .await
            .status(),
        StatusCode::BAD_REQUEST
    );

    // an app with a window is brought to the front; one without is started; an unknown id is refused
    let apps = body_of(call(&app, "GET", "/api/apps", &auth).await).await;
    let id_of = |name: &str| {
        apps["apps"]
            .as_array()
            .unwrap()
            .iter()
            .find(|a| a["name"] == name)
            .unwrap()["id"]
            .as_str()
            .unwrap()
            .to_owned()
    };
    let focused = post(&app, &format!("/api/launch/{}", id_of("Brave")), "").await;
    assert_eq!(
        body_of(focused).await,
        serde_json::json!({ "ok": true, "name": "Brave", "action": "focused" })
    );
    let started = post(&app, &format!("/api/launch/{}", id_of("Code")), "").await;
    assert_eq!(body_of(started).await["action"], "launched");
    assert_eq!(taskbar.launched(), ["C:\\TaskBar\\02 Code.lnk"]);
    assert_eq!(
        post(&app, "/api/launch/nope", "").await.status(),
        StatusCode::NOT_FOUND
    );
}

/// Reads the stream until `needle` shows up (or gives up after 3 s).
async fn read_until(body: &mut axum::body::Body, needle: &str) -> String {
    use http_body_util::BodyExt;
    let mut text = String::new();
    let deadline = tokio::time::Instant::now() + std::time::Duration::from_secs(3);
    while !text.contains(needle) {
        let frame = tokio::time::timeout_at(deadline, body.frame())
            .await
            .unwrap_or_else(|_| panic!("no `{needle}` in the stream so far: {text}"))
            .unwrap()
            .unwrap();
        if let Ok(data) = frame.into_data() {
            text.push_str(&String::from_utf8_lossy(&data));
        }
    }
    text
}

#[tokio::test]
async fn the_event_stream_pushes_a_topic_and_refuses_unknown_ones() {
    let (app, _) = app_on(Platform {
        audio: Some(Arc::new(ssd_core::ports::FakeAudio::default())),
        windows: Some(Arc::new(ssd_core::ports::FakeWindows::default())),
        ..Platform::default()
    });
    let auth = [("x-token", "tok")];
    for bad in [
        "/api/events",
        "/api/events?topics=",
        "/api/events?topics=audio,nope",
    ] {
        assert_eq!(
            call(&app, "GET", bad, &auth).await.status(),
            StatusCode::BAD_REQUEST,
            "{bad}"
        );
    }

    let response = call(&app, "GET", "/api/events?topics=audio,windows", &auth).await;
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(response.headers()["content-type"], "text/event-stream");
    let mut body = response.into_body();
    let mut all = read_until(&mut body, "event: windows").await;
    if !all.contains("event: audio") {
        all.push_str(&read_until(&mut body, "event: audio").await);
    }
    assert!(
        all.starts_with(
            "retry: 2000

"
        ),
        "{all}"
    );
    assert!(
        all.contains(
            "event: audio
data: {\"playback\":"
        ),
        "{all}"
    );
    assert!(
        all.contains(
            "event: windows
data: {\"windows\":["
        ),
        "{all}"
    );
    // a topic only goes again when it changed: with nothing changing, the next thing on the wire is the keep-alive or nothing
    assert_eq!(all.matches("event: audio").count(), 1, "{all}");
}

fn everything() -> Platform {
    Platform {
        audio: Some(Arc::new(ssd_core::ports::FakeAudio::default())),
        media: Some(Arc::new(ssd_core::ports::FakeMedia::default())),
        input: None,
        taskbar: Some(Arc::new(ssd_core::ports::FakeTaskbar::default())),
        windows: Some(Arc::new(ssd_core::ports::FakeWindows::default())),
        power: Some(Arc::new(ssd_core::ports::FakePower::default())),
        monitor: Some(Arc::new(ssd_core::ports::FakeMonitor)),
        notifications: Some(Arc::new(ssd_core::ports::FakeNotifications)),
        vcam: Some(Arc::new(ssd_core::ports::FakeVcam::default())),
        clock: None,
    }
}

#[tokio::test]
async fn power_actions_need_confirmation_and_the_countdown_shows_in_the_state() {
    let (app, _) = app_on(everything());
    let auth = [("x-token", "tok")];
    post(&app, "/api/refresh", "").await;

    let power = body_of(call(&app, "GET", "/api/power", &auth).await).await;
    assert_eq!(power["enabled"], true);
    assert_eq!(power["uptimeSec"], 3600);
    assert_eq!(
        (power["hibernate"].clone(), power["fastStartup"].clone()),
        (true.into(), true.into())
    );
    assert_eq!(power["scheduled"], serde_json::Value::Null);
    assert!(power["openApps"]
        .as_array()
        .unwrap()
        .iter()
        .any(|a| a["name"] == "Brave"));

    for (body, status) in [
        (
            r#"{"action":"explode","confirm":true}"#,
            StatusCode::BAD_REQUEST,
        ),
        (r#"{"action":"shutdown"}"#, StatusCode::BAD_REQUEST),
        (
            r#"{"action":"shutdown","confirm":true,"delaySec":-4}"#,
            StatusCode::BAD_REQUEST,
        ),
    ] {
        assert_eq!(
            post(&app, "/api/power", body).await.status(),
            status,
            "{body}"
        );
    }
    let asked = post(
        &app,
        "/api/power",
        r#"{"action":"shutdown","confirm":true,"delaySec":120,"force":true}"#,
    )
    .await;
    assert_eq!(asked.status(), StatusCode::OK);
    let asked = body_of(asked).await;
    assert_eq!(
        (asked["ok"].clone(), asked["action"].clone()),
        (true.into(), "shutdown".into())
    );
    assert!(asked["at"].as_i64().unwrap() > 0);

    let state = body_of(call(&app, "GET", "/api/state", &auth).await).await;
    assert_eq!(state["scheduled"]["action"], "shutdown");
    assert!(state["scheduled"]["inSec"].as_i64().unwrap() > 100);
    assert_eq!(state["scheduled"]["force"], true);

    let cancelled = post(&app, "/api/power", r#"{"action":"cancel"}"#).await;
    assert_eq!(
        body_of(cancelled).await,
        serde_json::json!({ "ok": true, "action": "cancel", "cancelled": true, "note": null })
    );
    let after = body_of(call(&app, "GET", "/api/state", &auth).await).await;
    assert!(after["scheduled"].is_null());
}

#[tokio::test]
async fn the_state_of_the_header_is_made_of_the_other_modules() {
    let (app, _) = app_on(everything());
    let auth = [("x-token", "tok")];
    post(&app, "/api/refresh", "").await;
    let apps = body_of(call(&app, "GET", "/api/apps", &auth).await).await;
    let brave = apps["apps"][0]["id"].clone();

    let state = body_of(call(&app, "GET", "/api/state", &auth).await).await;
    assert_eq!(state["running"], serde_json::json!([brave]));
    assert_eq!(state["open"], serde_json::json!([brave]));
    assert_eq!(
        state["volume"],
        serde_json::json!({ "level": 30, "muted": false })
    );
    assert_eq!(
        state["mic"],
        serde_json::json!({ "available": true, "muted": false })
    );
    assert_eq!(state["playing"]["session"], "s1");
    assert_eq!(state["playing"]["canToggle"], true);
    assert_eq!(state["miniPlayer"], true);
    assert!(
        state["ui"].as_u64().unwrap() > 0,
        "the build folder has files"
    );
    assert_eq!(
        state["appsRev"], 1,
        "one change since the start: the first read"
    );
}

#[tokio::test]
async fn power_controls_can_be_turned_off_in_the_config() {
    let (app, _) = app_configured(
        everything(),
        r#"{"token":"tok","powerControls":false,"miniPlayer":false}"#,
    );
    let off = post(
        &app,
        "/api/power",
        r#"{"action":"shutdown","confirm":true}"#,
    )
    .await;
    assert_eq!(off.status(), StatusCode::FORBIDDEN);
    let auth = [("x-token", "tok")];
    assert_eq!(
        body_of(call(&app, "GET", "/api/power", &auth).await).await["enabled"],
        false
    );
    let state = body_of(call(&app, "GET", "/api/state", &auth).await).await;
    assert_eq!(
        (state["miniPlayer"].clone(), state["playing"].clone()),
        (false.into(), serde_json::Value::Null)
    );
}

fn with_input(input: Arc<ssd_core::ports::FakeInput>) -> Platform {
    Platform {
        input: Some(input),
        ..everything()
    }
}

#[tokio::test]
async fn the_editor_saves_shortcuts_macros_and_hidden_apps() {
    let (app, _) = app_on(everything());
    let auth = [("x-token", "tok")];
    post(&app, "/api/refresh", "").await;
    let apps = body_of(call(&app, "GET", "/api/apps", &auth).await).await;
    let brave = apps["apps"][0]["id"].as_str().unwrap().to_owned();

    let editor = body_of(call(&app, "GET", "/api/editor", &auth).await).await;
    assert_eq!(editor["apps"][0]["canPlace"], true);
    assert_eq!(editor["apps"][0]["hidden"], false);
    assert_eq!(
        editor["devices"]["playback"][0],
        serde_json::json!({ "id": "out1", "name": "Alto-falantes" })
    );
    assert_eq!(editor["screens"], 2);
    assert!(editor["shortcuts"].as_array().unwrap().len() >= 9);

    let saved = post(&app, "/api/editor/shortcuts", r#"{"items":[{"id":"copy","label":"Copiar","keys":"Ctrl+C"},{"label":"Fechar","keys":"alt+f4"}]}"#).await;
    let saved = body_of(saved).await;
    assert_eq!(
        saved["shortcuts"][0],
        serde_json::json!({ "id": "copy", "label": "Copiar", "keys": "ctrl+c", "display": "Ctrl+C" })
    );
    assert!(saved["shortcuts"][1]["id"]
        .as_str()
        .unwrap()
        .starts_with("fechar-"));
    assert_eq!(
        post(
            &app,
            "/api/editor/shortcuts",
            r#"{"items":[{"label":"x","keys":"ctrl+nope"}]}"#
        )
        .await
        .status(),
        StatusCode::BAD_REQUEST
    );

    let macros = format!(
        r#"{{"items":[{{"label":"Jogar","page":"apps","steps":[{{"type":"launch","app":"{brave}"}},{{"type":"wait","ms":100}}]}}]}}"#
    );
    let saved = body_of(post(&app, "/api/editor/macros", &macros).await).await;
    assert_eq!(saved["macros"][0]["label"], "Jogar");
    let unknown = r#"{"items":[{"label":"x","steps":[{"type":"launch","app":"nope"}]}]}"#;
    assert_eq!(
        post(&app, "/api/editor/macros", unknown).await.status(),
        StatusCode::BAD_REQUEST
    );

    let hidden = format!(r#"{{"hidden":["{brave}","{brave}"]}}"#);
    assert_eq!(
        post(&app, "/api/editor/apps", &hidden).await.status(),
        StatusCode::OK
    );
    assert_eq!(
        post(&app, "/api/editor/apps", r#"{"hidden":["nope"]}"#)
            .await
            .status(),
        StatusCode::BAD_REQUEST
    );
    let after = body_of(call(&app, "GET", "/api/apps", &auth).await).await;
    assert!(
        after["apps"]
            .as_array()
            .unwrap()
            .iter()
            .all(|a| a["id"] != brave.as_str()),
        "a hidden app leaves the Apps page"
    );
    let editor = body_of(call(&app, "GET", "/api/editor", &auth).await).await;
    assert_eq!(
        editor["apps"][0]["hidden"], true,
        "but the editor still lists it"
    );

    let list = body_of(call(&app, "GET", "/api/macros", &auth).await).await;
    assert_eq!(list["macros"][0]["page"], "apps");
    assert_eq!(list["macros"][0]["steps"], 2);
}

#[tokio::test]
async fn the_editor_can_be_turned_off() {
    let (app, _) = app_configured(everything(), r#"{"token":"tok","editor":false}"#);
    assert_eq!(
        call(&app, "GET", "/api/editor", &[("x-token", "tok")])
            .await
            .status(),
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        post(&app, "/api/editor/shortcuts", r#"{"items":[]}"#)
            .await
            .status(),
        StatusCode::FORBIDDEN
    );
}

#[tokio::test]
async fn every_saved_change_asks_the_open_panels_to_reload() {
    let state = state_configured(r#"{"token":"tok"}"#, everything());
    let app = router(state.clone());
    post(&app, "/api/refresh", "").await;
    let apps = body_of(call(&app, "GET", "/api/apps", &[("x-token", "tok")]).await).await;
    let hidden = format!(
        r#"{{"hidden":["{}"]}}"#,
        apps["apps"][0]["id"].as_str().unwrap()
    );
    assert!(events(&state).is_empty(), "reading asks for nothing");

    for (saved, (path, body)) in [
        (
            "/api/editor/shortcuts",
            r#"{"items":[{"label":"Copiar","keys":"ctrl+c"}]}"#,
        ),
        (
            "/api/editor/macros",
            r#"{"items":[{"label":"Esperar","steps":[{"type":"wait","ms":100}]}]}"#,
        ),
        ("/api/editor/apps", hidden.as_str()),
        ("/api/layout", r#"{"page":"apps","order":["a:one"]}"#),
    ]
    .into_iter()
    .enumerate()
    {
        assert_eq!(
            post(&app, path, body).await.status(),
            StatusCode::OK,
            "{path}"
        );
        let queued = events(&state);
        assert_eq!(queued.len(), saved + 1, "{path}: one event for one save");
        assert_eq!(
            queued[saved],
            ("refresh".to_owned(), serde_json::Value::Null),
            "{path}"
        );
    }
}

#[tokio::test]
async fn a_refused_change_leaves_the_panels_alone() {
    let paths = [
        "/api/editor/shortcuts",
        "/api/editor/macros",
        "/api/editor/apps",
        "/api/layout",
    ];
    for (config, status) in [
        (r#"{"token":"tok"}"#, StatusCode::BAD_REQUEST),
        (r#"{"token":"tok","editor":false}"#, StatusCode::FORBIDDEN),
    ] {
        let state = state_configured(config, everything());
        let app = router(state.clone());
        for path in paths {
            let bad = r#"{"items":"x","hidden":"x","page":"x"}"#;
            assert_eq!(post(&app, path, bad).await.status(), status, "{path}");
        }
        assert!(events(&state).is_empty(), "{config}");
    }
}

/// A POST body with the revision the editor saw when it opened.
fn on_revision(body: &str, revision: &serde_json::Value) -> String {
    format!(
        r#"{},"revision":{revision}}}"#,
        body.strip_suffix('}').unwrap()
    )
}

#[tokio::test]
async fn a_save_over_an_old_revision_is_a_409_and_keeps_what_the_other_saved() {
    let state = state_configured(r#"{"token":"tok"}"#, everything());
    let app = router(state.clone());
    let auth = [("x-token", "tok")];
    post(&app, "/api/refresh", "").await;
    let opened = body_of(call(&app, "GET", "/api/editor", &auth).await).await;
    let layout = body_of(call(&app, "GET", "/api/layout", &auth).await).await;
    let apps: Vec<String> = opened["apps"]
        .as_array()
        .unwrap()
        .iter()
        .map(|a| a["id"].as_str().unwrap().to_owned())
        .collect();
    let (first, second) = (
        format!(r#"{{"hidden":["{}"]}}"#, apps[0]),
        format!(r#"{{"hidden":["{}"]}}"#, apps[1]),
    );

    // (route, what A saves, what B saves, the revision both saw)
    let lists = [
        (
            "/api/editor/shortcuts",
            r#"{"items":[{"label":"De A","keys":"ctrl+c"}]}"#,
            r#"{"items":[{"label":"De B","keys":"ctrl+v"}]}"#,
            &opened["revisions"]["shortcuts"],
        ),
        (
            "/api/editor/macros",
            r#"{"items":[{"label":"De A","steps":[{"type":"wait","ms":100}]}]}"#,
            r#"{"items":[{"label":"De B","steps":[{"type":"wait","ms":100}]}]}"#,
            &opened["revisions"]["macros"],
        ),
        (
            "/api/editor/apps",
            first.as_str(),
            second.as_str(),
            &opened["revisions"]["apps"],
        ),
        (
            "/api/layout",
            r#"{"page":"apps","order":["a:one","a:two"]}"#,
            r#"{"page":"apps","order":["a:two","a:one"]}"#,
            &layout["revisions"]["apps"],
        ),
    ];
    for (path, a, b, seen) in lists {
        assert!(seen.is_u64(), "{path}: {seen}");
        let saved = post(&app, path, &on_revision(a, seen)).await;
        assert_eq!(saved.status(), StatusCode::OK, "{path}");
        let saved = body_of(saved).await;
        let queued = events(&state).len();
        let before =
            std::fs::read_to_string(state.config.locked().dir().join("config.json")).unwrap();

        let refused = post(&app, path, &on_revision(b, seen)).await;
        assert_eq!(refused.status(), StatusCode::CONFLICT, "{path}");
        assert!(body_of(refused).await["error"].is_string());
        let after =
            std::fs::read_to_string(state.config.locked().dir().join("config.json")).unwrap();
        assert_eq!(before, after, "{path}: what A saved stays");
        assert_eq!(
            events(&state).len(),
            queued,
            "{path}: nothing changed, nothing to reload"
        );

        // the revision the save answered with is the one to build on
        let next = if path == "/api/layout" {
            &saved["revisions"]["apps"]
        } else {
            &saved["revision"]
        };
        assert_ne!(next, seen, "{path}");
        let again = post(&app, path, &on_revision(b, next)).await;
        assert_eq!(
            again.status(),
            StatusCode::OK,
            "{path}: after reloading, saving works"
        );
    }
}

#[tokio::test]
async fn each_list_has_its_own_revision_and_a_save_without_one_is_still_accepted() {
    let (app, _) = app_on(everything());
    let auth = [("x-token", "tok")];
    let opened = body_of(call(&app, "GET", "/api/editor", &auth).await).await;
    let layout = body_of(call(&app, "GET", "/api/layout", &auth).await).await;

    // moving keys around does not get in the way of someone editing macros, nor of the other page's order
    assert_eq!(
        post(&app, "/api/layout", r#"{"page":"apps","order":["a:one"]}"#)
            .await
            .status(),
        StatusCode::OK
    );
    let moved = body_of(call(&app, "GET", "/api/layout", &auth).await).await;
    assert_ne!(moved["revisions"]["apps"], layout["revisions"]["apps"]);
    assert_eq!(
        moved["revisions"]["shortcuts"],
        layout["revisions"]["shortcuts"]
    );
    let macros = r#"{"items":[{"label":"x","steps":[{"type":"wait","ms":100}]}]}"#;
    let saved = post(
        &app,
        "/api/editor/macros",
        &on_revision(macros, &opened["revisions"]["macros"]),
    )
    .await;
    assert_eq!(saved.status(), StatusCode::OK);
    let now = body_of(call(&app, "GET", "/api/editor", &auth).await).await;
    assert_eq!(
        now["revisions"]["shortcuts"],
        opened["revisions"]["shortcuts"]
    );
    assert_eq!(now["revisions"]["apps"], opened["revisions"]["apps"]);

    // without a revision, as the panels of before send it, the save goes through
    for (path, body) in [
        ("/api/editor/macros", macros),
        ("/api/editor/shortcuts", r#"{"items":[]}"#),
        ("/api/editor/apps", r#"{"hidden":[]}"#),
        ("/api/layout", r#"{"page":"apps","order":[]}"#),
    ] {
        assert_eq!(
            post(&app, path, body).await.status(),
            StatusCode::OK,
            "{path}"
        );
        for bad in ["null", "-1", "1.5", r#""7""#, "4294967296"] {
            let body = on_revision(body, &serde_json::from_str(bad).unwrap());
            assert_eq!(
                post(&app, path, &body).await.status(),
                StatusCode::BAD_REQUEST,
                "{path} {bad}"
            );
        }
    }
}

#[tokio::test]
async fn a_macro_runs_its_steps_reports_each_one_and_hands_the_camera_back() {
    let input = Arc::new(ssd_core::ports::FakeInput::default());
    let (app, _) = app_configured(
        with_input(input.clone()),
        r#"{"token":"tok","macros":[{"id":"m1","label":"Mix","page":"shortcuts","steps":[
            {"type":"keys","keys":"ctrl+c"},{"type":"media","key":"next"},{"type":"volume","level":55},{"type":"mute","muted":true},
            {"type":"output","device":"out2","name":"Fone"},{"type":"output","device":"gone","name":"Sumiu"},
            {"type":"launch","app":"nope"},{"type":"wait","ms":100},{"type":"camera","on":true}]}]}"#,
    );
    let auth = [("x-token", "tok")];
    let ran = body_of(post(&app, "/api/macro/m1", "").await).await;
    assert_eq!(ran["ok"], false, "two steps failed");
    assert_eq!(ran["label"], "Mix");
    let steps = ran["steps"].as_array().unwrap();
    assert_eq!(steps.len(), 9);
    assert_eq!(steps[0], serde_json::json!({ "type": "keys", "ok": true }));
    assert_eq!(
        steps[5],
        serde_json::json!({ "type": "output", "ok": false, "error": "device not found: Sumiu" })
    );
    assert_eq!(
        steps[6],
        serde_json::json!({ "type": "launch", "ok": false, "error": "app not on the taskbar anymore" })
    );
    assert_eq!(
        ran["client"],
        serde_json::json!([{ "type": "camera", "on": true }])
    );
    assert_eq!(input.pressed(), vec![vec![0x11, b'C'], vec![0xb0]]);
    let volume = body_of(call(&app, "GET", "/api/volume", &auth).await).await;
    assert_eq!(volume, serde_json::json!({ "level": 55, "muted": true }));
    let audio = body_of(call(&app, "GET", "/api/audio", &auth).await).await;
    assert_eq!(audio["playback"][1]["default"], true);
    assert_eq!(
        post(&app, "/api/macro/nope", "").await.status(),
        StatusCode::NOT_FOUND
    );
}

#[tokio::test]
async fn the_monitor_routes_and_the_streams_that_carry_them() {
    let (app, _) = app_on(everything());
    let auth = [("x-token", "tok")];
    let sample = body_of(call(&app, "GET", "/api/monitor/sample", &auth).await).await;
    assert_eq!(sample["cpu"]["usage"], 12.5);
    assert!(body_of(call(&app, "GET", "/api/monitor/fps", &auth).await)
        .await
        .is_null());
    let top = body_of(call(&app, "GET", "/api/monitor/processes", &auth).await).await;
    assert_eq!(top["cpu"][0]["name"], "game");
    let info = body_of(call(&app, "GET", "/api/monitor/info", &auth).await).await;
    assert_eq!(info["host"], "FAKE-PC");

    // the sample is pushed as the `monitor` event, the program list as `processes`, and the frame rate as `game`
    let response = call(
        &app,
        "GET",
        "/api/events?topics=monitor,processes,game",
        &auth,
    )
    .await;
    let mut body = response.into_body();
    let mut seen = read_until(&mut body, "event: monitor").await;
    for topic in ["event: processes", "event: game"] {
        if !seen.contains(topic) {
            seen.push_str(&read_until(&mut body, topic).await);
        }
    }
    assert!(seen.contains("event: game\ndata: null"), "{seen}");
}

async fn post_bytes(app: &Router, uri: &str, body: Vec<u8>) -> Response {
    let request = Request::builder()
        .method("POST")
        .uri(uri)
        .header("host", "127.0.0.1:7878")
        .header("x-token", "tok")
        .body(Body::from(body))
        .unwrap();
    app.clone().oneshot(request).await.unwrap()
}

#[tokio::test]
async fn the_phone_camera_frames_the_stream_the_status_and_the_direct_camera() {
    let vcam = Arc::new(ssd_core::ports::FakeVcam::default());
    let (app, _) = app_on(Platform {
        vcam: Some(vcam.clone()),
        ..Platform::default()
    });
    let auth = [("x-token", "tok")];
    let mut jpeg = vec![0xff, 0xd8, 0xff, 0xe0];
    jpeg.extend(std::iter::repeat_n(7u8, 2000));

    // nothing yet: the stream shows the "no signal" picture, the status says nobody is sending
    let idle = body_of(call(&app, "GET", "/api/camera/status", &auth).await).await;
    assert_eq!(
        (
            idle["live"].clone(),
            idle["fps"].clone(),
            idle["wanted"].clone()
        ),
        (false.into(), 0.into(), false.into())
    );
    assert!(idle["link"]
        .as_str()
        .unwrap()
        .contains("/camera.html?token=tok"));
    assert_eq!(idle["direct"]["name"], "Stream Deck Camera");

    let mut stream = call(&app, "GET", "/api/camera/stream", &auth).await;
    assert!(stream.headers()["content-type"]
        .to_str()
        .unwrap()
        .starts_with("multipart/x-mixed-replace; boundary="));
    let first = read_until(stream.body_mut(), "image/jpeg").await;
    assert!(first.starts_with("--ssdframe"), "{first:.60}");

    // a frame is answered with 204 and tells the phone somebody watches (this stream)
    let sent = post_bytes(&app, "/api/camera/frame", jpeg.clone()).await;
    assert_eq!(sent.status(), StatusCode::NO_CONTENT);
    assert_eq!(sent.headers()["x-camera-wanted"], "1");
    for bad in [
        vec![1, 2, 3, 4, 5],
        vec![0xff, 0xd8],
        vec![0xff, 0xd8, 0xff, 0xe0]
            .into_iter()
            .chain(std::iter::repeat_n(0, 1_600_000))
            .collect::<Vec<u8>>(),
    ] {
        assert!(post_bytes(&app, "/api/camera/frame", bad)
            .await
            .status()
            .is_client_error());
    }
    let live = body_of(call(&app, "GET", "/api/camera/status", &auth).await).await;
    assert_eq!(live["live"], true);
    assert_eq!(live["viewers"], 1);
    assert!(live["ageMs"].as_u64().unwrap() < 2000);
    drop(stream);
    assert_eq!(
        vcam.log(),
        vec!["feed 2004".to_owned()],
        "the direct camera got the good frame only"
    );

    // the direct camera needs an explicit confirmation; copy-link puts the OBS link on the clipboard
    assert_eq!(
        post(&app, "/api/camera/direct/install", "{}")
            .await
            .status(),
        StatusCode::BAD_REQUEST
    );
    assert_eq!(
        post(&app, "/api/camera/direct/install", r#"{"confirm":true}"#)
            .await
            .status(),
        StatusCode::OK
    );
    assert_eq!(
        post(&app, "/api/camera/direct/uninstall", r#"{"confirm":true}"#)
            .await
            .status(),
        StatusCode::OK
    );
    assert_eq!(
        post(&app, "/api/camera/copy-link", "").await.status(),
        StatusCode::OK
    );
    let log = vcam.log();
    assert_eq!(&log[1..3], ["install", "uninstall"]);
    assert!(
        log[3].starts_with("clipboard http://127.0.0.1:")
            && log[3].contains("/camera.html?token=tok"),
        "{log:?}"
    );
}

// ---- webhooks (ADR 0010)

/// A request with a body and any method, with the webhook key (or whatever header the case needs).
async fn send(
    app: &Router,
    method: &str,
    uri: &str,
    headers: &[(&str, &str)],
    body: &str,
) -> Response {
    let mut builder = Request::builder()
        .method(method)
        .uri(uri)
        .header("host", "127.0.0.1:7878");
    for (k, v) in headers {
        builder = builder.header(*k, *v);
    }
    app.clone()
        .oneshot(builder.body(Body::from(body.to_owned())).unwrap())
        .await
        .unwrap()
}

const HOOK_KEY: &str = "hookkey";

fn hook_app() -> Router {
    app_configured(
        Platform::default(),
        r#"{"token":"tok","webhookKey":"hookkey"}"#,
    )
    .0
}

#[tokio::test]
async fn the_webhook_key_opens_the_hooks_in_all_three_places_and_nothing_else() {
    let app = hook_app();
    for headers in [
        vec![("authorization", "Bearer hookkey")],
        vec![("authorization", "bearer hookkey")],
        vec![("x-token", HOOK_KEY)],
    ] {
        let r = send(&app, "POST", "/api/hook/refresh", &headers, "").await;
        assert_eq!(r.status(), StatusCode::OK, "{headers:?}");
    }
    assert_eq!(
        send(&app, "POST", "/api/hook/refresh?key=hookkey", &[], "")
            .await
            .status(),
        StatusCode::OK
    );
    // the key is not the phone's token: it opens no other route, and ?key= means nothing outside the hooks
    for (uri, headers) in [
        ("/api/ping", vec![("x-token", HOOK_KEY)]),
        ("/api/volume", vec![("authorization", "Bearer hookkey")]),
        ("/api/ping?key=hookkey", vec![]),
        ("/api/hook/refresh", vec![("x-token", "wrong")]),
        ("/api/hook/refresh", vec![]),
    ] {
        let method = if uri.starts_with("/api/hook") {
            "POST"
        } else {
            "GET"
        };
        let r = send(&app, method, uri, &headers, "").await;
        assert_eq!(r.status(), StatusCode::UNAUTHORIZED, "{uri} {headers:?}");
    }
    // the phone's token still opens the hooks
    assert_eq!(
        send(&app, "POST", "/api/hook/refresh", &[("x-token", "tok")], "")
            .await
            .status(),
        StatusCode::OK
    );
}

#[tokio::test]
async fn a_hook_with_a_wrong_key_counts_as_a_failed_attempt_and_locks_the_address_out() {
    let app = hook_app();
    for _ in 0..10 {
        send(
            &app,
            "POST",
            "/api/hook/refresh",
            &[("x-token", "nope")],
            "",
        )
        .await;
    }
    let r = send(
        &app,
        "POST",
        "/api/hook/refresh",
        &[("x-token", HOOK_KEY)],
        "",
    )
    .await;
    assert_eq!(r.status(), StatusCode::TOO_MANY_REQUESTS);
}

#[tokio::test]
async fn a_cross_origin_page_cannot_use_the_hooks_even_with_the_key() {
    let app = hook_app();
    let r = send(
        &app,
        "POST",
        "/api/hook/notify",
        &[
            ("x-token", HOOK_KEY),
            ("origin", "https://evil.example.com"),
        ],
        "hi",
    )
    .await;
    assert_eq!(r.status(), StatusCode::FORBIDDEN);
}

#[tokio::test]
async fn notify_goto_and_refresh_queue_numbered_events() {
    let app = hook_app();
    let auth = [("authorization", "Bearer hookkey")];
    let a = body_of(send(&app, "POST", "/api/hook/notify", &auth, "build done").await).await;
    assert_eq!(a, serde_json::json!({ "ok": true, "seq": 1 }));
    let b = send(
        &app,
        "POST",
        "/api/hook/notify",
        &auth,
        r#"{"title":"CI","text":"verde"}"#,
    )
    .await;
    assert_eq!(body_of(b).await["seq"], 2);
    assert_eq!(
        body_of(send(&app, "POST", "/api/hook/goto/som", &auth, "").await).await["seq"],
        3
    );
    assert_eq!(
        body_of(send(&app, "POST", "/api/hook/refresh", &auth, "").await).await["seq"],
        4
    );
    for bad in ["/api/hook/goto/Some%20Page", "/api/hook/goto/a/b"] {
        assert_eq!(
            send(&app, "POST", bad, &auth, "").await.status(),
            StatusCode::BAD_REQUEST,
            "{bad}"
        );
    }
    for bad in ["", r#"{"title":"x"}"#, &"x".repeat(501)] {
        assert_eq!(
            send(&app, "POST", "/api/hook/notify", &auth, bad)
                .await
                .status(),
            StatusCode::BAD_REQUEST
        );
    }
    assert_eq!(
        send(&app, "POST", "/api/hook/notify", &auth, &"x".repeat(9000))
            .await
            .status(),
        StatusCode::PAYLOAD_TOO_LARGE
    );
}

#[tokio::test]
async fn values_are_set_read_listed_expire_and_are_removed() {
    let app = hook_app();
    let auth = [("x-token", HOOK_KEY)];
    let set = send(&app, "PUT", "/api/hook/push/temp.cpu", &auth, "21.5").await;
    assert_eq!(set.status(), StatusCode::OK);
    assert_eq!(
        send(&app, "POST", "/api/hook/push/note", &auth, r#"{"a":[1,2]}"#)
            .await
            .status(),
        StatusCode::OK
    );
    let got = body_of(send(&app, "GET", "/api/hook/push/temp.cpu", &auth, "").await).await;
    assert_eq!(got["data"], 21.5);
    let listed = body_of(send(&app, "GET", "/api/hook/push", &auth, "").await).await;
    assert_eq!(
        listed["values"]["note"]["data"],
        serde_json::json!({ "a": [1, 2] })
    );
    assert!(listed["version"].as_u64().unwrap() >= 2);
    assert_eq!(
        send(&app, "DELETE", "/api/hook/push/note", &auth, "")
            .await
            .status(),
        StatusCode::OK
    );
    assert_eq!(
        send(&app, "DELETE", "/api/hook/push/note", &auth, "")
            .await
            .status(),
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        send(&app, "GET", "/api/hook/push/note", &auth, "")
            .await
            .status(),
        StatusCode::NOT_FOUND
    );
    for bad in [
        "/api/hook/push/a%20b",
        "/api/hook/push/x?ttl=abc",
        "/api/hook/push/x?ttl=99999999999",
    ] {
        assert_eq!(
            send(&app, "PUT", bad, &auth, "1").await.status(),
            StatusCode::BAD_REQUEST,
            "{bad}"
        );
    }
    assert_eq!(
        send(&app, "PUT", "/api/hook/push/empty", &auth, "")
            .await
            .status(),
        StatusCode::BAD_REQUEST
    );
    // a ttl of 1 s: gone after it
    send(&app, "PUT", "/api/hook/push/brief?ttl=1", &auth, "x").await;
    tokio::time::sleep(std::time::Duration::from_millis(1100)).await;
    assert_eq!(
        send(&app, "GET", "/api/hook/push/brief", &auth, "")
            .await
            .status(),
        StatusCode::NOT_FOUND
    );
}

#[tokio::test]
async fn the_hook_topics_stream_the_values_and_the_events() {
    let app = hook_app();
    let auth = [("x-token", "tok")];
    send(&app, "PUT", "/api/hook/push/k", &auth, "7").await;
    send(&app, "POST", "/api/hook/notify", &auth, "oi").await;
    let response = call(&app, "GET", "/api/events?topics=push,panel", &auth).await;
    assert_eq!(response.status(), StatusCode::OK);
    let mut body = response.into_body();
    let mut all = read_until(&mut body, "event: push").await;
    if !all.contains("event: panel") {
        all.push_str(&read_until(&mut body, "event: panel").await);
    }
    assert!(all.contains(r#""values":{"k":{"data":7"#), "{all}");
    assert!(
        all.contains(r#""events":[{"seq":1,"kind":"notify""#),
        "{all}"
    );
}

#[tokio::test]
async fn the_token_in_the_address_works_for_pairing_and_ping_only() {
    let (app, _) = app();
    assert_eq!(
        call(&app, "GET", "/api/ping?token=tok", &[]).await.status(),
        StatusCode::OK
    );
    let paired = call(&app, "GET", "/?token=tok", &[("accept", "text/html")]).await;
    assert_eq!(paired.status(), StatusCode::FOUND);
    // the camera page link keeps working: it is one of the interface's own files
    assert_eq!(
        call(&app, "GET", "/app.js?token=tok", &[]).await.status(),
        StatusCode::FOUND
    );
    // anywhere else the address does not carry the token
    for uri in [
        "/api/volume?token=tok",
        "/api/events?topics=state&token=tok",
        "/api/pair-code?token=tok",
    ] {
        assert_eq!(
            call(&app, "GET", uri, &[]).await.status(),
            StatusCode::UNAUTHORIZED,
            "{uri}"
        );
    }
    assert_eq!(
        send(&app, "POST", "/api/mic?token=tok", &[], "{}")
            .await
            .status(),
        StatusCode::UNAUTHORIZED
    );
    // the header and the cookie still open everything
    assert_eq!(
        call(&app, "GET", "/api/pair-code", &[("x-token", "tok")])
            .await
            .status(),
        StatusCode::OK
    );
    assert_eq!(
        call(
            &app,
            "GET",
            "/api/pair-code",
            &[("cookie", "ssd_token=tok")]
        )
        .await
        .status(),
        StatusCode::OK
    );
}

// ---- automation rules (ADR 0011)

/// A state (not only a router) with this config and these ports, to step the rules by hand.
fn rules_state(rules: &str, platform: Platform) -> Arc<AppState> {
    state_configured(&format!(r#"{{"token":"tok","rules":{rules}}}"#), platform)
}

/// A state of its own folder, for the tests that also look inside it (the queued panel events, the rules).
fn state_configured(config_json: &str, platform: Platform) -> Arc<AppState> {
    static NEXT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let dir = std::env::temp_dir().join(format!(
        "ssd-api-rules-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
    ));
    let _ = std::fs::remove_dir_all(&dir); // as in app_configured
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("config.json"), config_json).unwrap();
    AppState::new(Config::load(&dir).unwrap(), "PC", dir, platform)
}

fn events(state: &AppState) -> Vec<(String, serde_json::Value)> {
    let json = state.push.locked().events_json();
    json["events"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| (e["kind"].as_str().unwrap().to_owned(), e["data"].clone()))
        .collect()
}

#[tokio::test]
async fn a_rule_switches_the_page_while_the_player_plays_and_takes_it_back_after() {
    let media = Arc::new(ssd_core::ports::FakeMedia::default());
    let state = rules_state(
        r#"[{"id":"som","whileActive":true,"when":{"type":"media-playing"},"do":{"type":"goto","page":"sound"}}]"#,
        Platform {
            media: Some(media.clone()),
            ..Platform::default()
        },
    );
    crate::automation::tick(&state, 1_000).await;
    assert_eq!(
        events(&state),
        [(
            "goto".to_owned(),
            serde_json::json!({ "page": "sound", "rule": "som" })
        )]
    );
    // pause the player: the rule ends once the condition has been off for a few seconds
    media
        .control("s1", ssd_core::ports::MediaAction::Pause)
        .unwrap();
    crate::automation::tick(&state, 2_000).await;
    assert_eq!(events(&state).len(), 1);
    crate::automation::tick(&state, 7_000).await;
    assert_eq!(
        events(&state)[1],
        ("back".to_owned(), serde_json::json!({ "rule": "som" }))
    );
}

#[tokio::test]
async fn a_cpu_rule_notifies_after_the_time_and_a_push_rule_keeps_a_value_then_removes_it() {
    let state = rules_state(
        r#"[{"id":"cpu","for":3,"when":{"type":"cpu-above","percent":10},"do":{"type":"notify","title":"PC","text":"CPU alta"}},
            {"id":"marca","whileActive":true,"when":{"type":"cpu-above","percent":10},"for":0,"do":{"type":"push","key":"cpu.alta","value":"sim"}}]"#,
        Platform {
            monitor: Some(Arc::new(ssd_core::ports::FakeMonitor)),
            ..Platform::default()
        },
    );
    crate::automation::tick(&state, 1_000).await;
    assert!(
        state.push.locked().get("cpu.alta", 1_000).is_some(),
        "the push rule has no wait"
    );
    assert!(events(&state).is_empty(), "the notice waits 3 s");
    crate::automation::tick(&state, 4_000).await;
    assert_eq!(
        events(&state),
        [(
            "notify".to_owned(),
            serde_json::json!({ "title": "PC", "text": "CPU alta" })
        )]
    );
    // editing the rules ends the push rule: its value goes away
    state
        .config
        .locked()
        .update(&serde_json::Map::new())
        .unwrap();
    let mut patch = serde_json::Map::new();
    patch.insert("rules".into(), serde_json::json!([]));
    state.config.locked().update(&patch).unwrap();
    crate::automation::tick(&state, 5_000).await;
    assert!(state.push.locked().get("cpu.alta", 5_000).is_none());
}

#[tokio::test]
async fn a_time_window_rule_follows_the_clock() {
    let clock = Arc::new(ssd_core::ports::FakeClock::default());
    let state = rules_state(
        r#"[{"id":"noite","when":{"type":"time-window","from":"22:00","to":"06:00"},"do":{"type":"notify","text":"boa noite"}}]"#,
        Platform {
            clock: Some(clock.clone()),
            ..Platform::default()
        },
    );
    crate::automation::tick(&state, 1_000).await;
    assert!(events(&state).is_empty(), "noon is outside the window");
    clock.set(23 * 60);
    crate::automation::tick(&state, 2_000).await;
    assert_eq!(events(&state).len(), 1);
}

#[tokio::test]
async fn an_invalid_list_is_refused_whole_and_the_status_says_why() {
    let state = rules_state(
        r#"[{"id":"ok","when":{"type":"media-playing"},"do":{"type":"goto","page":"pc"}},{"id":"mau","when":{"type":"nope"},"do":{"type":"goto","page":"pc"}}]"#,
        Platform::default(),
    );
    crate::automation::tick(&state, 1_000).await;
    let app = router(state);
    let status = body_of(call(&app, "GET", "/api/rules", &[("x-token", "tok")]).await).await;
    assert_eq!(status["rules"], serde_json::json!([]));
    assert!(
        status["error"].as_str().unwrap().contains("rule 2"),
        "{status}"
    );
}

#[tokio::test]
async fn the_rules_can_be_paused_from_the_phone_and_the_webhook_key_cannot_do_it() {
    let state = rules_state("[]", Platform::default());
    let app = router(state.clone());
    let auth = [("x-token", "tok")];
    let paused =
        body_of(send(&app, "POST", "/api/rules/pause", &auth, r#"{"minutes":10}"#).await).await;
    assert!(paused["pausedUntil"].as_u64().is_some());
    assert!(body_of(call(&app, "GET", "/api/rules", &auth).await).await["pausedUntil"].is_u64());
    let resumed =
        body_of(send(&app, "POST", "/api/rules/pause", &auth, r#"{"minutes":0}"#).await).await;
    assert!(resumed["pausedUntil"].is_null());
    for bad in [
        r#"{"minutes":-1}"#,
        r#"{"minutes":1441}"#,
        r#"{"minutes":"x"}"#,
        "{}",
        "nope",
    ] {
        assert_eq!(
            send(&app, "POST", "/api/rules/pause", &auth, bad)
                .await
                .status(),
            StatusCode::BAD_REQUEST,
            "{bad}"
        );
    }
    let key = [("authorization", "Bearer hookkey")];
    let (hook_app, _) = app_configured(
        Platform::default(),
        r#"{"token":"tok","webhookKey":"hookkey"}"#,
    );
    assert_eq!(
        send(
            &hook_app,
            "POST",
            "/api/rules/pause",
            &key,
            r#"{"minutes":5}"#
        )
        .await
        .status(),
        StatusCode::UNAUTHORIZED
    );
}

// ---- the manager's routes

const LOCAL: [u8; 4] = [127, 0, 0, 1];

async fn manager_call(
    app: &Router,
    method: &str,
    headers: &[(&str, &str)],
    host: &str,
    from: [u8; 4],
    secure: bool,
) -> StatusCode {
    let mut builder = Request::builder()
        .method(method)
        .uri("/api/manager/ping")
        .header("host", host);
    for (name, value) in headers {
        builder = builder.header(*name, *value);
    }
    let mut request = builder.body(Body::empty()).unwrap();
    request
        .extensions_mut()
        .insert(ConnectInfo(SocketAddr::from((from, 40000))));
    if secure {
        request.extensions_mut().insert(Secure);
    }
    app.clone().oneshot(request).await.unwrap().status()
}

fn key_in(state: &AppState) -> String {
    std::fs::read_to_string(state.config.locked().dir().join("manager.key")).unwrap()
}

#[tokio::test]
async fn every_start_writes_a_new_manager_key_and_only_the_newest_opens() {
    let state = state_configured(r#"{"token":"tok"}"#, Platform::default());
    let app = router(state.clone());
    // before the agent has a key, nothing opens
    for candidate in ["", "tok"] {
        let headers = [("x-manager-key", candidate)];
        assert_eq!(
            manager_call(&app, "GET", &headers, "127.0.0.1:7878", LOCAL, false).await,
            StatusCode::UNAUTHORIZED
        );
    }
    state.new_manager_key().unwrap();
    let first = key_in(&state);
    assert_eq!(first.len(), 64, "256 bits as hex");
    assert!(first.bytes().all(|b| b.is_ascii_hexdigit()));
    state.new_manager_key().unwrap();
    let second = key_in(&state);
    assert_ne!(first, second);
    for (key, status) in [
        (&second, StatusCode::OK),
        (&first, StatusCode::UNAUTHORIZED),
    ] {
        let headers = [("x-manager-key", key.as_str())];
        for host in ["127.0.0.1:7878", "localhost:7878"] {
            assert_eq!(
                manager_call(&app, "GET", &headers, host, LOCAL, false).await,
                status
            );
        }
    }
}

#[tokio::test]
async fn the_token_and_the_webhook_key_do_not_open_the_manager_and_failures_lock_out() {
    let state = state_configured(
        r#"{"token":"tok","webhookKey":"hook-key-0123456789"}"#,
        Platform::default(),
    );
    state.new_manager_key().unwrap();
    let key = key_in(&state);
    let app = router(state);
    let attempts: [&[(&str, &str)]; 5] = [
        &[],
        &[("x-manager-key", "wrong")],
        &[("x-token", "tok")],
        &[("cookie", "ssd_token=tok")],
        &[
            ("authorization", "Bearer hook-key-0123456789"),
            ("x-manager-key", "hook-key-0123456789"),
        ],
    ];
    // ten failures in a minute, whatever was tried
    for attempt in attempts.iter().cycle().take(10) {
        assert_eq!(
            manager_call(&app, "GET", attempt, "127.0.0.1:7878", LOCAL, false).await,
            StatusCode::UNAUTHORIZED,
            "{attempt:?}"
        );
    }
    let right = [("x-manager-key", key.as_str())];
    assert_eq!(
        manager_call(&app, "GET", &right, "127.0.0.1:7878", LOCAL, false).await,
        StatusCode::TOO_MANY_REQUESTS
    );
}

#[tokio::test]
async fn the_manager_routes_are_not_there_for_the_network() {
    let state = state_configured(r#"{"token":"tok"}"#, Platform::default());
    state.new_manager_key().unwrap();
    let key = key_in(&state);
    let app = router(state);
    let right = [("x-manager-key", key.as_str()), ("x-token", "tok")];
    for (host, from, secure) in [
        ("127.0.0.1:7878", LOCAL, true), // an HTTPS port, even from this PC
        ("192.168.0.2:7879", [192, 168, 0, 9], true), // a phone on the Wi-Fi
        ("127.0.0.1:7878", [192, 168, 0, 9], false),
        ("192.168.0.2:7878", LOCAL, false),
    ] {
        for method in ["GET", "POST"] {
            assert_eq!(
                manager_call(&app, method, &right, host, from, secure).await,
                StatusCode::NOT_FOUND,
                "{method} {host} {from:?} {secure}"
            );
        }
    }
    // a change asked by a page of another site is refused even with the key
    let foreign = [
        ("x-manager-key", key.as_str()),
        ("origin", "https://example.com"),
    ];
    assert_eq!(
        manager_call(&app, "POST", &foreign, "127.0.0.1:7878", LOCAL, false).await,
        StatusCode::FORBIDDEN
    );
}

// ---- apps added in the manager

/// An agent with a fake PC, a manager key, and a folder with "programs" to add.
struct Manager {
    state: Arc<AppState>,
    app: Router,
    taskbar: Arc<ssd_core::ports::FakeTaskbar>,
    programs: PathBuf,
}

impl Manager {
    /// Everything a macro needs, with this fake taskbar to see what it started.
    fn platform(taskbar: &Arc<ssd_core::ports::FakeTaskbar>) -> Platform {
        Platform {
            taskbar: Some(taskbar.clone()),
            ..with_input(Arc::new(ssd_core::ports::FakeInput::default()))
        }
    }

    async fn new(config_json: &str) -> Self {
        let taskbar = Arc::new(ssd_core::ports::FakeTaskbar::default());
        let platform = Self::platform(&taskbar);
        Self::on(state_configured(config_json, platform), taskbar).await
    }

    async fn on(state: Arc<AppState>, taskbar: Arc<ssd_core::ports::FakeTaskbar>) -> Self {
        state.new_manager_key().unwrap();
        let programs = state.config.locked().dir().join("segredo-programas");
        std::fs::create_dir_all(&programs).unwrap();
        state.refresh_apps().await;
        Self {
            app: router(state.clone()),
            state,
            taskbar,
            programs,
        }
    }

    fn file(&self, name: &str) -> String {
        let path = self.programs.join(name);
        std::fs::write(&path, name).unwrap();
        path.to_string_lossy().into_owned()
    }

    async fn ask(
        &self,
        method: &str,
        uri: &str,
        body: serde_json::Value,
    ) -> (StatusCode, serde_json::Value) {
        let key = key_in(&self.state);
        let headers = [("x-manager-key", key.as_str())];
        let body = if body.is_null() {
            String::new()
        } else {
            body.to_string()
        };
        let response = send(&self.app, method, uri, &headers, &body).await;
        let status = response.status();
        (status, body_of(response).await)
    }

    async fn add(&self, body: serde_json::Value) -> (StatusCode, serde_json::Value) {
        self.ask("POST", "/api/manager/apps", body).await
    }

    async fn added(&self, body: serde_json::Value) -> String {
        let (status, answer) = self.add(body).await;
        assert_eq!(status, StatusCode::OK, "{answer}");
        answer["id"].as_str().unwrap().to_owned()
    }

    async fn phone(&self, uri: &str) -> serde_json::Value {
        body_of(call(&self.app, "GET", uri, &[("x-token", "tok")]).await).await
    }

    /// The ids and names the phone shows on the Apps page.
    async fn keys(&self) -> Vec<(String, String)> {
        self.phone("/api/apps").await["apps"]
            .as_array()
            .unwrap()
            .iter()
            .map(|a| {
                (
                    a["id"].as_str().unwrap().to_owned(),
                    a["name"].as_str().unwrap().to_owned(),
                )
            })
            .collect()
    }

    fn config(&self) -> serde_json::Value {
        let file = self.state.config.locked().dir().join("config.json");
        serde_json::from_str(&std::fs::read_to_string(file).unwrap()).unwrap()
    }
}

const TOKEN_ONLY: &str = r#"{"token":"tok"}"#;

#[tokio::test]
async fn an_added_program_is_a_key_with_name_and_icon_and_the_panels_are_told() {
    let m = Manager::new(TOKEN_ONLY).await;
    let before = m.keys().await.len();
    let rev = m.phone("/api/state").await["appsRev"].as_u64().unwrap();
    let path = m.file("Meu Programa.exe");
    let id = m.added(serde_json::json!({ "path": path })).await;
    assert!(ssd_core::custom::is_id(&id));
    let keys = m.keys().await;
    assert_eq!(keys.len(), before + 1);
    assert_eq!(
        keys.last().unwrap(),
        &(id.clone(), "Meu Programa".to_owned())
    );
    let apps = m.phone("/api/apps").await;
    let own = apps["apps"].as_array().unwrap().last().unwrap().clone();
    assert_eq!(own["hasIcon"], true);
    assert!(!own["iconVersion"].as_str().unwrap().is_empty());
    let icon = call(
        &m.app,
        "GET",
        &format!("/api/icon/{id}"),
        &[("x-token", "tok")],
    )
    .await;
    assert_eq!(icon.status(), StatusCode::OK);
    assert_eq!(
        m.phone("/api/state").await["appsRev"].as_u64().unwrap(),
        rev + 1
    );
    assert_eq!(events(&m.state).last().unwrap().0, "refresh");
    // a shortcut too, with a name of the person's
    let link = m.file("Atalho.lnk");
    m.added(serde_json::json!({ "path": link, "name": "  Meu atalho " }))
        .await;
    assert_eq!(m.keys().await.last().unwrap().1, "Meu atalho");
}

#[tokio::test]
async fn what_cannot_be_added_is_refused_with_its_reason_and_nothing_is_saved() {
    let m = Manager::new(TOKEN_ONLY).await;
    let good = m.file("bom.exe");
    let script = m.file("outro.bat");
    let folder = m.programs.join("pasta.exe");
    std::fs::create_dir_all(&folder).unwrap();
    let gone = m.programs.join("nao-existe.exe");
    for (body, reason) in [
        (serde_json::json!({}), "path"),
        (serde_json::json!({ "path": 7 }), "path"),
        (serde_json::json!({ "path": "" }), "path"),
        (serde_json::json!({ "path": "a\nb.exe" }), "path"),
        (
            serde_json::json!({ "path": format!("C:\\{}.exe", "a".repeat(300)) }),
            "path",
        ),
        (serde_json::json!({ "path": script }), "extension"),
        (
            serde_json::json!({ "path": "https://example.com/site.url" }),
            "extension",
        ),
        (serde_json::json!({ "path": "relativo.exe" }), "relative"),
        (
            serde_json::json!({ "path": r"\\servidor\pasta\a.exe" }),
            "network",
        ),
        (serde_json::json!({ "path": "N:/a.exe" }), "network"),
        (serde_json::json!({ "path": gone }), "missing"),
        (serde_json::json!({ "path": folder }), "not-a-file"),
        (serde_json::json!({ "path": good, "name": "   " }), "name"),
        (
            serde_json::json!({ "path": good, "name": "n".repeat(41) }),
            "name",
        ),
        (serde_json::json!({ "path": good, "name": 1 }), "name"),
        (
            serde_json::json!({ "path": good, "args": "a".repeat(1025) }),
            "args",
        ),
        (
            serde_json::json!({ "path": good, "args": "a\r\nb" }),
            "args",
        ),
        (
            serde_json::json!({ "path": good, "cwd": gone }),
            "cwd-folder",
        ),
        (
            serde_json::json!({ "path": good, "cwd": good }),
            "cwd-folder",
        ),
        (
            serde_json::json!({ "path": good, "cwd": r"\\servidor\pasta" }),
            "cwd-folder",
        ),
    ] {
        let reason = reason.strip_prefix("cwd-").unwrap_or(reason);
        let (status, answer) = m.add(body.clone()).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{body} {answer}");
        assert_eq!(answer["reason"], reason, "{body} {answer}");
        assert!(answer["error"].is_string());
    }
    let (status, _) = m
        .ask("POST", "/api/manager/apps", serde_json::json!("x"))
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(m.config().get("customApps"), None, "nothing was written");
    // the limit
    for n in 0..60 {
        m.added(serde_json::json!({ "path": good, "args": format!("-n {n}") }))
            .await;
    }
    let (status, answer) = m
        .add(serde_json::json!({ "path": good, "args": "-n 60" }))
        .await;
    assert_eq!(
        (status, &answer["reason"]),
        (StatusCode::BAD_REQUEST, &serde_json::json!("limit"))
    );
}

#[tokio::test]
async fn the_same_program_and_arguments_is_a_409_and_other_arguments_are_another_key() {
    let m = Manager::new(TOKEN_ONLY).await;
    let path = m.file("jogo.exe");
    m.added(serde_json::json!({ "path": path })).await;
    let (status, answer) = m
        .add(serde_json::json!({ "path": path.to_uppercase().replace(".EXE", ".exe"), "name": "Outro" }))
        .await;
    if cfg!(windows) {
        assert_eq!(
            (status, &answer["reason"]),
            (StatusCode::CONFLICT, &serde_json::json!("duplicate"))
        );
    }
    let (status, _) = m.add(serde_json::json!({ "path": path })).await;
    assert_eq!(status, StatusCode::CONFLICT);
    let second = m
        .added(serde_json::json!({ "path": path, "args": "-janela", "name": "Jogo em janela" }))
        .await;
    assert!(m.keys().await.iter().any(|(id, _)| *id == second));
    // changing one into the other is the same conflict
    let (status, answer) = m
        .ask(
            "POST",
            &format!("/api/manager/apps/{second}"),
            serde_json::json!({ "args": "" }),
        )
        .await;
    assert_eq!(
        (status, &answer["reason"]),
        (StatusCode::CONFLICT, &serde_json::json!("duplicate"))
    );
}

#[tokio::test]
async fn an_added_app_of_a_pinned_program_lives_beside_it() {
    // the fake taskbar pins C:\Brave\brave.exe; the added entry starts the same program
    let m = Manager::new(
        r#"{"token":"tok","customApps":[{"id":"x000000000001","name":"Brave privado","path":"C:\\Brave\\brave.exe","args":"--incognito"}]}"#,
    )
    .await;
    let keys = m.keys().await;
    let names: Vec<&str> = keys.iter().map(|(_, name)| name.as_str()).collect();
    assert_eq!(names, ["Brave", "Code", "Terminal", "Brave privado"]);
}

#[tokio::test]
async fn an_added_app_survives_a_restart_and_works_like_the_others() {
    let m = Manager::new(TOKEN_ONLY).await;
    let path = m.file("brave.exe"); // the fake windows have a "brave" open
    let id = m
        .added(serde_json::json!({ "path": path, "name": "Navegador", "args": "-x" }))
        .await;

    // a new agent on the same folder
    let dir = m.state.config.locked().dir().to_owned();
    let taskbar = Arc::new(ssd_core::ports::FakeTaskbar::default());
    let platform = Manager::platform(&taskbar);
    let restarted = AppState::new(Config::load(&dir).unwrap(), "PC", dir, platform);
    let m = Manager::on(restarted, taskbar).await;
    assert_eq!(
        m.keys().await.last().unwrap(),
        &(id.clone(), "Navegador".to_owned())
    );
    assert_eq!(
        post(&m.app, "/api/refresh", "").await.status(),
        StatusCode::OK
    );
    assert!(
        m.keys().await.iter().any(|(key, _)| *key == id),
        "Atualizar keeps it"
    );
    assert!(m.phone("/api/state").await["running"]
        .as_array()
        .unwrap()
        .contains(&serde_json::json!(id)));

    // order, macros, hiding
    let order = format!(r#"{{"page":"apps","order":["a:{id}"]}}"#);
    assert_eq!(
        post(&m.app, "/api/layout", &order).await.status(),
        StatusCode::OK
    );
    let macros = format!(
        r#"{{"items":[{{"id":"abrir","label":"Abrir tudo","steps":[{{"type":"launch","app":"{id}"}}]}}]}}"#
    );
    assert_eq!(
        post(&m.app, "/api/editor/macros", &macros).await.status(),
        StatusCode::OK
    );
    let ran = body_of(post(&m.app, "/api/macro/abrir", "").await).await;
    assert_eq!(ran["ok"], true, "{ran}");
    let hidden = format!(r#"{{"hidden":["{id}"]}}"#);
    assert_eq!(
        post(&m.app, "/api/editor/apps", &hidden).await.status(),
        StatusCode::OK
    );
    assert!(!m.keys().await.iter().any(|(key, _)| *key == id));
    let editor = m.phone("/api/editor").await;
    assert!(editor["apps"]
        .as_array()
        .unwrap()
        .iter()
        .any(|a| a["id"] == id.as_str() && a["hidden"] == true));
}

#[tokio::test]
async fn a_tap_starts_the_added_shortcut_and_says_when_the_file_is_gone() {
    let m = Manager::new(TOKEN_ONLY).await;
    let path = m.file("ferramenta.exe");
    let id = m.added(serde_json::json!({ "path": path })).await;
    let launched = post(&m.app, &format!("/api/launch/{id}"), "").await;
    assert_eq!(launched.status(), StatusCode::OK);
    assert_eq!(body_of(launched).await["action"], "launched");
    assert!(m
        .taskbar
        .launched()
        .last()
        .unwrap()
        .ends_with(&format!("{id}.lnk")));

    std::fs::remove_file(&path).unwrap();
    assert!(
        m.keys().await.iter().any(|(key, _)| *key == id),
        "the key stays"
    );
    let gone = post(&m.app, &format!("/api/launch/{id}"), "").await;
    assert_eq!(gone.status(), StatusCode::GONE);
    assert!(body_of(gone).await["error"]
        .as_str()
        .unwrap()
        .contains("not found"));
    let (_, list) = m
        .ask("GET", "/api/manager/apps", serde_json::Value::Null)
        .await;
    let apps = list["apps"].as_array().unwrap();
    let own = apps.iter().find(|a| a["id"] == id.as_str()).unwrap();
    assert_eq!(
        (&own["missing"], &own["source"]),
        (&serde_json::json!(true), &serde_json::json!("custom"))
    );
    assert_eq!(own["path"], path.as_str());
    assert!(apps
        .iter()
        .filter(|a| a["source"] == "taskbar")
        .all(|a| a["missing"] == false && a.get("path").is_none()));
    // and after Atualizar it is still there
    post(&m.app, "/api/refresh", "").await;
    assert!(m.keys().await.iter().any(|(key, _)| *key == id));
}

#[tokio::test]
async fn changing_an_added_app_changes_only_its_own_fields() {
    let m = Manager::new(TOKEN_ONLY).await;
    let path = m.file("a.exe");
    let id = m
        .added(serde_json::json!({ "path": path, "args": "-1" }))
        .await;
    let folder = m.programs.to_string_lossy().into_owned();
    let uri = format!("/api/manager/apps/{id}");
    let (status, answer) = m
        .ask("POST", &uri, serde_json::json!({ "name": "Novo", "cwd": folder, "path": "C:\\x.exe", "id": "xffffffffffff", "typingKeys": true }))
        .await;
    assert_eq!(status, StatusCode::OK, "{answer}");
    let config = m.config();
    assert_eq!(
        config["customApps"][0],
        serde_json::json!({ "id": id, "name": "Novo", "path": path, "args": "-1", "cwd": folder })
    );
    assert_eq!(config.get("typingKeys"), None);
    assert_eq!(m.keys().await.last().unwrap().1, "Novo");
    for (body, reason) in [
        (serde_json::json!({ "name": "" }), "name"),
        (serde_json::json!({ "args": 3 }), "args"),
        (serde_json::json!({ "cwd": "nada" }), "folder"),
    ] {
        let (status, answer) = m.ask("POST", &uri, body).await;
        assert_eq!(
            (status, &answer["reason"]),
            (StatusCode::BAD_REQUEST, &serde_json::json!(reason))
        );
    }
}

#[tokio::test]
async fn removing_an_app_takes_what_was_its_own_and_a_macro_holds_it() {
    let m = Manager::new(TOKEN_ONLY).await;
    let kept = m.file("fica.exe");
    let kept = m.added(serde_json::json!({ "path": kept })).await;
    let path = m.file("sai.exe");
    let id = m.added(serde_json::json!({ "path": path })).await;
    let order = format!(r#"{{"page":"apps","order":["a:{id}","a:{kept}"]}}"#);
    post(&m.app, "/api/layout", &order).await;
    post(
        &m.app,
        "/api/editor/apps",
        &format!(r#"{{"hidden":["{id}","{kept}"]}}"#),
    )
    .await;
    let macros = format!(
        r#"{{"items":[{{"label":"Usa um","steps":[{{"type":"place","app":"{id}","monitor":0,"zone":"left"}}]}},{{"label":"Outra","steps":[{{"type":"wait","ms":100}}]}}]}}"#
    );
    assert_eq!(
        post(&m.app, "/api/editor/macros", &macros).await.status(),
        StatusCode::OK
    );
    let uri = format!("/api/manager/apps/{id}");
    let (status, answer) = m.ask("DELETE", &uri, serde_json::Value::Null).await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(answer["reason"], "in-use");
    assert_eq!(answer["macros"], serde_json::json!(["Usa um"]));

    post(&m.app, "/api/editor/macros", r#"{"items":[]}"#).await;
    let dir = m.state.config.locked().dir().to_owned();
    let lnk = dir.join("custom-apps").join(format!("{id}.lnk"));
    let icon = dir.join("icons").join(format!("{id}.png"));
    assert!(lnk.is_file() && icon.is_file());
    let (status, answer) = m.ask("DELETE", &uri, serde_json::Value::Null).await;
    assert_eq!(status, StatusCode::OK, "{answer}");
    assert!(!lnk.exists() && !icon.exists());
    assert!(
        std::path::Path::new(&path).is_file(),
        "the program itself is the person's"
    );
    let config = m.config();
    assert_eq!(config["customApps"].as_array().unwrap().len(), 1);
    assert_eq!(config["hidden"], serde_json::json!([kept]));
    assert_eq!(
        config["tileOrder"]["apps"],
        serde_json::json!([format!("a:{kept}")])
    );
    assert!(!m.keys().await.iter().any(|(key, _)| *key == id));
    assert_eq!(events(&m.state).last().unwrap().0, "refresh");
    let (status, _) = m.ask("DELETE", &uri, serde_json::Value::Null).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn pinned_apps_are_only_hidden_and_the_phone_cannot_add_or_remove() {
    let m = Manager::new(TOKEN_ONLY).await;
    let pinned = m.keys().await[0].0.clone();
    for (method, body) in [
        ("DELETE", serde_json::Value::Null),
        ("POST", serde_json::json!({ "name": "x" })),
    ] {
        let (status, answer) = m
            .ask(method, &format!("/api/manager/apps/{pinned}"), body)
            .await;
        assert_eq!(
            (status, &answer["reason"]),
            (StatusCode::CONFLICT, &serde_json::json!("taskbar")),
            "{method}"
        );
    }
    assert!(m.keys().await.iter().any(|(key, _)| *key == pinned));
    let body = serde_json::json!({ "path": m.file("p.exe") }).to_string();
    let token = [("x-token", "tok")];
    for (method, uri) in [
        ("GET", "/api/manager/apps"),
        ("POST", "/api/manager/apps"),
        ("DELETE", "/api/manager/apps/x000000000001"),
    ] {
        let refused = send(&m.app, method, uri, &token, &body).await;
        assert_eq!(refused.status(), StatusCode::UNAUTHORIZED, "{method} {uri}");
    }
    assert_eq!(m.config().get("customApps"), None);
}

#[tokio::test]
async fn nothing_the_phone_reads_carries_a_path() {
    let m = Manager::new(TOKEN_ONLY).await;
    let path = m.file("segredo.exe");
    let folder = m.programs.to_string_lossy().into_owned();
    let id = m
        .added(serde_json::json!({ "path": path, "args": "--segredo-args", "cwd": folder }))
        .await;
    let macros =
        format!(r#"{{"items":[{{"label":"M","steps":[{{"type":"launch","app":"{id}"}}]}}]}}"#);
    post(&m.app, "/api/editor/macros", &macros).await;
    let mut seen = vec![events_text(&m.state)];
    for uri in [
        "/api/apps",
        "/api/editor",
        "/api/state",
        "/api/layout",
        "/api/macros",
        "/api/power",
        "/api/windows",
    ] {
        seen.push(m.phone(uri).await.to_string());
    }
    std::fs::remove_file(&path).unwrap();
    let gone = body_of(post(&m.app, &format!("/api/launch/{id}"), "").await).await;
    let ran = body_of(
        post(
            &m.app,
            &format!(
                "/api/macro/{}",
                m.phone("/api/macros").await["macros"][0]["id"]
                    .as_str()
                    .unwrap()
            ),
            "",
        )
        .await,
    )
    .await;
    seen.extend([gone.to_string(), ran.to_string()]);
    for text in seen {
        assert!(
            !text.contains("segredo-") && !text.contains(".lnk"),
            "{text}"
        );
    }
}

fn events_text(state: &AppState) -> String {
    state.push.locked().events_json().to_string()
}

#[tokio::test]
async fn a_broken_custom_apps_list_leaves_the_agent_up_with_the_good_entries() {
    for broken in [
        r#""nada""#,
        r#"[1, {"id":"x000000000001"}, {"id":"x000000000002","name":"Bom","path":"C:\\bom.exe"}]"#,
    ] {
        let m = Manager::new(&format!(r#"{{"token":"tok","customApps":{broken}}}"#)).await;
        let keys = m.keys().await;
        assert_eq!(
            keys.len(),
            if broken.starts_with('[') { 4 } else { 3 },
            "{broken}"
        );
        // adding does not throw the broken lines away
        let path = m.file("novo.exe");
        m.added(serde_json::json!({ "path": path })).await;
        if broken.starts_with('[') {
            assert_eq!(m.config()["customApps"].as_array().unwrap().len(), 4);
        }
    }
}

// ---- a name and a picture of the person's own

fn picture(width: u32, shade: u8) -> Vec<u8> {
    let mut out = Vec::new();
    {
        let mut encoder = png::Encoder::new(&mut out, width, width);
        encoder.set_color(png::ColorType::Rgb);
        encoder.set_depth(png::BitDepth::Eight);
        let mut writer = encoder.write_header().unwrap();
        writer
            .write_image_data(&vec![shade; (width * width * 3) as usize])
            .unwrap();
    }
    out
}

impl Manager {
    async fn upload(&self, id: &str, bytes: Vec<u8>) -> StatusCode {
        let request = Request::builder()
            .method("POST")
            .uri(format!("/api/manager/apps/{id}/icon"))
            .header("host", "127.0.0.1:7878")
            .header("x-manager-key", key_in(&self.state))
            .header("content-type", "image/png")
            .body(Body::from(bytes))
            .unwrap();
        self.app.clone().oneshot(request).await.unwrap().status()
    }

    /// The name, the icon version and the icon's bytes the phone gets for an app.
    async fn seen(&self, id: &str) -> (String, String, Vec<u8>) {
        let apps = self.phone("/api/apps").await;
        let app = apps["apps"]
            .as_array()
            .unwrap()
            .iter()
            .find(|a| a["id"] == id)
            .unwrap()
            .clone();
        let version = app["iconVersion"].as_str().unwrap().to_owned();
        let uri = format!("/api/icon/{id}?v={version}");
        let icon = call(&self.app, "GET", &uri, &[("x-token", "tok")]).await;
        let bytes = axum::body::to_bytes(icon.into_body(), 1 << 20)
            .await
            .unwrap();
        (
            app["name"].as_str().unwrap().to_owned(),
            version,
            bytes.to_vec(),
        )
    }

    async fn listed(&self, id: &str) -> serde_json::Value {
        let (_, list) = self
            .ask("GET", "/api/manager/apps", serde_json::Value::Null)
            .await;
        list["apps"]
            .as_array()
            .unwrap()
            .iter()
            .find(|a| a["id"] == id)
            .unwrap()
            .clone()
    }
}

#[tokio::test]
async fn a_pinned_and_an_added_app_take_a_name_and_a_picture_and_give_the_originals_back() {
    let m = Manager::new(TOKEN_ONLY).await;
    let pinned = m.keys().await[0].0.clone();
    let path = m.file("terminal.exe");
    let added = m
        .added(serde_json::json!({ "path": path, "name": "Original" }))
        .await;
    for id in [pinned, added] {
        let (name, version, icon) = m.seen(&id).await;
        let rev = m.phone("/api/state").await["appsRev"].as_u64().unwrap();
        let uri = format!("/api/manager/apps/{id}/name");
        let (status, answer) = m
            .ask(
                "POST",
                &uri,
                serde_json::json!({ "name": "  Do meu jeito " }),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{answer}");
        let mine = picture(64, 200);
        assert_eq!(m.upload(&id, mine.clone()).await, StatusCode::OK);
        assert_eq!(events(&m.state).last().unwrap().0, "refresh");
        assert!(m.phone("/api/state").await["appsRev"].as_u64().unwrap() > rev);
        let (new_name, new_version, new_icon) = m.seen(&id).await;
        assert_eq!(new_name, "Do meu jeito");
        assert_ne!(
            new_version, version,
            "the address of the icon changes with the picture"
        );
        assert_eq!(new_icon, mine);
        // another picture, another address
        assert_eq!(m.upload(&id, picture(32, 10)).await, StatusCode::OK);
        assert_ne!(m.seen(&id).await.1, new_version);

        let entry = m.listed(&id).await;
        assert_eq!(
            (
                &entry["name"],
                &entry["originalName"],
                &entry["renamed"],
                &entry["ownIcon"]
            ),
            (
                &serde_json::json!("Do meu jeito"),
                &serde_json::json!(name),
                &serde_json::json!(true),
                &serde_json::json!(true)
            )
        );
        // the editor and the windows show the same name
        let editor = m.phone("/api/editor").await;
        assert!(editor["apps"]
            .as_array()
            .unwrap()
            .iter()
            .any(|a| a["id"] == id.as_str() && a["name"] == "Do meu jeito"));

        // each is given back on its own
        let (status, _) = m.ask("DELETE", &uri, serde_json::Value::Null).await;
        assert_eq!(status, StatusCode::OK);
        let seen = m.seen(&id).await;
        assert_eq!(seen.0, name);
        assert_ne!(
            seen.2, icon,
            "the picture stays when only the name is given back"
        );
        let (status, _) = m
            .ask(
                "DELETE",
                &format!("/api/manager/apps/{id}/icon"),
                serde_json::Value::Null,
            )
            .await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(m.seen(&id).await, (name, version, icon));
        let dir = m.state.config.locked().dir().to_owned();
        assert!(!dir.join("custom-icons").join(format!("{id}.png")).exists());
    }
    assert_eq!(m.config()["appOverrides"], serde_json::json!({}));
}

#[tokio::test]
async fn a_name_and_a_picture_survive_a_restart_and_a_new_reading_of_the_taskbar() {
    let m = Manager::new(TOKEN_ONLY).await;
    let pinned = m.keys().await[1].0.clone();
    let (status, _) = m
        .ask(
            "POST",
            &format!("/api/manager/apps/{pinned}/name"),
            serde_json::json!({ "name": "Editor" }),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(m.upload(&pinned, picture(16, 90)).await, StatusCode::OK);
    let seen = m.seen(&pinned).await;
    assert_eq!(
        post(&m.app, "/api/refresh", "").await.status(),
        StatusCode::OK
    );
    assert_eq!(m.seen(&pinned).await, seen);
    let dir = m.state.config.locked().dir().to_owned();
    let taskbar = Arc::new(ssd_core::ports::FakeTaskbar::default());
    let platform = Manager::platform(&taskbar);
    let restarted = AppState::new(Config::load(&dir).unwrap(), "PC", dir, platform);
    let m = Manager::on(restarted, taskbar).await;
    assert_eq!(m.seen(&pinned).await, seen);
}

#[tokio::test]
async fn a_bad_picture_or_name_is_refused_and_nothing_changes() {
    let m = Manager::new(TOKEN_ONLY).await;
    let id = m.keys().await[0].0.clone();
    let before = m.seen(&id).await;
    let good = picture(32, 1);
    let mut forged = good.clone();
    forged[19] = 255;
    for bad in [
        Vec::new(),
        b"<svg/>".to_vec(),
        vec![0xff, 0xd8, 0xff, 0xe0],
        good[..good.len() - 1].to_vec(),
        good[..40].to_vec(),
        picture(257, 1),
        forged,
        vec![0; 300 * 1024],
    ] {
        let length = bad.len();
        assert_eq!(
            m.upload(&id, bad).await,
            StatusCode::BAD_REQUEST,
            "{length} bytes"
        );
    }
    assert_eq!(
        m.upload(&id, vec![0; 600 * 1024]).await,
        StatusCode::PAYLOAD_TOO_LARGE
    );
    for body in [
        serde_json::json!({}),
        serde_json::json!({ "name": "" }),
        serde_json::json!({ "name": "n".repeat(41) }),
        serde_json::json!({ "name": 4 }),
    ] {
        let (status, answer) = m
            .ask("POST", &format!("/api/manager/apps/{id}/name"), body)
            .await;
        assert_eq!(
            (status, &answer["reason"]),
            (StatusCode::BAD_REQUEST, &serde_json::json!("name"))
        );
    }
    assert_eq!(m.upload("zzzz", good.clone()).await, StatusCode::NOT_FOUND);
    assert_eq!(
        m.upload("..%2f..%2fx", good.clone()).await,
        StatusCode::NOT_FOUND
    );
    // the phone cannot
    let refused = send(
        &m.app,
        "POST",
        &format!("/api/manager/apps/{id}/name"),
        &[("x-token", "tok")],
        r#"{"name":"x"}"#,
    )
    .await;
    assert_eq!(refused.status(), StatusCode::UNAUTHORIZED);
    assert_eq!(m.seen(&id).await, before);
    assert_eq!(m.config().get("appOverrides"), None);
    assert!(!m.state.config.locked().dir().join("custom-icons").exists());
}

#[tokio::test]
async fn removing_an_added_app_takes_its_name_and_picture_too() {
    let m = Manager::new(TOKEN_ONLY).await;
    let path = m.file("x.exe");
    let id = m.added(serde_json::json!({ "path": path })).await;
    m.ask(
        "POST",
        &format!("/api/manager/apps/{id}/name"),
        serde_json::json!({ "name": "Y" }),
    )
    .await;
    assert_eq!(m.upload(&id, picture(8, 8)).await, StatusCode::OK);
    let file = m
        .state
        .config
        .locked()
        .dir()
        .join("custom-icons")
        .join(format!("{id}.png"));
    assert!(file.is_file());
    let (status, _) = m
        .ask(
            "DELETE",
            &format!("/api/manager/apps/{id}"),
            serde_json::Value::Null,
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert!(!file.exists());
    assert_eq!(m.config()["appOverrides"], serde_json::json!({}));
}

// ---- the tabs of the panel

async fn tabs(m: &Manager) -> serde_json::Value {
    m.phone("/api/layout").await["sections"].clone()
}

#[tokio::test]
async fn the_tabs_are_all_five_until_the_manager_chooses() {
    let m = Manager::new(TOKEN_ONLY).await;
    let all = serde_json::json!(["apps", "windows", "sound", "pc", "power"]);
    assert_eq!(tabs(&m).await, all);
    // a broken list in the file is the same as none
    for broken in [r#"["sound"]"#, r#"["apps","apps"]"#, r#""apps""#, "[]"] {
        let m = Manager::new(&format!(r#"{{"token":"tok","sections":{broken}}}"#)).await;
        assert_eq!(tabs(&m).await, all, "{broken}");
    }
    let m = Manager::new(r#"{"token":"tok","sections":["pc","apps"]}"#).await;
    assert_eq!(tabs(&m).await, serde_json::json!(["pc", "apps"]));
}

#[tokio::test]
async fn only_the_manager_saves_a_valid_list_of_tabs_and_the_panels_are_told() {
    let m = Manager::new(TOKEN_ONLY).await;
    let seen = m.phone("/api/layout").await["revisions"]["sections"].clone();
    let uri = "/api/manager/sections";
    for bad in [
        serde_json::json!({}),
        serde_json::json!({ "sections": [] }),
        serde_json::json!({ "sections": ["sound"] }),
        serde_json::json!({ "sections": ["apps", "apps"] }),
        serde_json::json!({ "sections": ["apps", "camera"] }),
        serde_json::json!({ "sections": "apps" }),
        serde_json::json!({ "sections": ["apps"], "revision": "x" }),
    ] {
        let (status, _) = m.ask("POST", uri, bad.clone()).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{bad}");
    }
    assert_eq!(m.config().get("sections"), None);
    assert!(events(&m.state).is_empty());
    let phone = send(
        &m.app,
        "POST",
        uri,
        &[("x-token", "tok")],
        r#"{"sections":["apps"]}"#,
    )
    .await;
    assert_eq!(phone.status(), StatusCode::UNAUTHORIZED);

    let (status, saved) = m
        .ask(
            "POST",
            uri,
            serde_json::json!({ "sections": ["sound", "apps"], "revision": seen }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{saved}");
    assert_eq!(tabs(&m).await, serde_json::json!(["sound", "apps"]));
    assert_eq!(events(&m.state).last().unwrap().0, "refresh");
    // over an old revision: nothing written
    let (status, _) = m
        .ask(
            "POST",
            uri,
            serde_json::json!({ "sections": ["apps"], "revision": seen }),
        )
        .await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(tabs(&m).await, serde_json::json!(["sound", "apps"]));
    let (status, _) = m
        .ask(
            "POST",
            uri,
            serde_json::json!({ "sections": ["apps"], "revision": saved["revision"] }),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    // moving keys keeps the tabs, and the answer of the layout carries them
    let moved = body_of(
        post(
            &m.app,
            "/api/layout",
            r#"{"page":"apps","order":["a:one"]}"#,
        )
        .await,
    )
    .await;
    assert_eq!(moved["sections"], serde_json::json!(["apps"]));
}

#[tokio::test]
async fn energia_is_not_hidden_while_an_action_is_scheduled() {
    let m = Manager::new(TOKEN_ONLY).await;
    let scheduled = post(
        &m.app,
        "/api/power",
        r#"{"action":"shutdown","confirm":true,"delaySec":600}"#,
    )
    .await;
    assert_eq!(scheduled.status(), StatusCode::OK);
    let uri = "/api/manager/sections";
    let (status, answer) = m
        .ask(
            "POST",
            uri,
            serde_json::json!({ "sections": ["apps", "pc"] }),
        )
        .await;
    assert_eq!(
        (status, &answer["reason"]),
        (StatusCode::CONFLICT, &serde_json::json!("scheduled"))
    );
    assert!(answer["error"].as_str().unwrap().contains("cancel"));
    assert_eq!(m.config().get("sections"), None);
    // moving it is fine
    let (status, _) = m
        .ask(
            "POST",
            uri,
            serde_json::json!({ "sections": ["power", "apps"] }),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        post(&m.app, "/api/power", r#"{"action":"cancel"}"#)
            .await
            .status(),
        StatusCode::OK
    );
    let (status, _) = m
        .ask("POST", uri, serde_json::json!({ "sections": ["apps"] }))
        .await;
    assert_eq!(status, StatusCode::OK);
}
