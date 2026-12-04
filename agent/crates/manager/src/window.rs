//! The window: WebView2 in a Win32 window (`tao` and `wry`). One thread watches the agent and tells the window what to show; another
//! waits for a second copy of the manager asking this one to come to the front.
use std::borrow::Cow;
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU16, Ordering};
use std::sync::mpsc::{self, Receiver};
use std::sync::Arc;
use std::time::Duration;

use tao::dpi::{LogicalSize, PhysicalPosition};
use tao::event::{Event, WindowEvent};
use tao::event_loop::{ControlFlow, EventLoopBuilder, EventLoopProxy};
use tao::platform::windows::WindowExtWindows;
use tao::window::WindowBuilder;
use windows::core::PCWSTR;
use windows::Win32::Foundation::{
    CloseHandle, GetLastError, ERROR_ALREADY_EXISTS, HANDLE, WAIT_OBJECT_0,
};
use windows::Win32::Security::{GetTokenInformation, TokenElevation, TOKEN_ELEVATION, TOKEN_QUERY};
use windows::Win32::System::Threading::{
    CreateEventW, CreateMutexW, GetCurrentProcess, OpenProcessToken, SetEvent, WaitForSingleObject,
    INFINITE,
};
use windows::Win32::UI::WindowsAndMessaging::{
    AllowSetForegroundWindow, MessageBoxW, ASFW_ANY, MB_ICONWARNING, MB_OK,
};
use wry::http::{header::CONTENT_TYPE, Response};
use wry::{
    DragDropEvent, NewWindowResponse, PageLoadEvent, WebContext, WebViewBuilder,
    WebViewBuilderExtWindows,
};

use crate::agent::{self, Waiting, OWN_PAGE};
use crate::chooser;
use crate::options::Options;

const TITLE: &str = "Self Stream Deck — Gerenciador";
const WAITING_PAGE: &[u8] = include_str!("waiting.html").as_bytes();
const NO_WEBVIEW2: &str = "O gerenciador precisa do Microsoft Edge WebView2 Runtime, que não foi encontrado neste computador.\n\nBaixe e instale em https://developer.microsoft.com/microsoft-edge/webview2/ e abra o gerenciador de novo.";
/// A bar over the panel when the manager runs as administrator: Windows does not let files be dragged from a normal program into it.
const ELEVATED_NOTICE: &str = r#"
window.addEventListener('DOMContentLoaded', () => {
  const bar = document.createElement('div');
  bar.id = 'manager-elevated';
  bar.setAttribute('role', 'alert');
  bar.style.cssText = 'position:fixed;left:0;right:0;bottom:0;z-index:99999;display:flex;gap:12px;align-items:center;justify-content:center;padding:8px 12px;font:13px "Segoe UI",system-ui,sans-serif;background:#4a3510;color:#ffe2ab;';
  const text = document.createElement('span');
  text.textContent = 'Aberto como administrador: arrastar arquivos para esta janela não funciona. Feche e abra sem "Executar como administrador".';
  const close = document.createElement('button');
  close.type = 'button';
  close.textContent = 'Entendi';
  close.style.cssText = 'font:inherit;padding:2px 10px;border-radius:6px;border:1px solid #ffe2ab;background:transparent;color:#ffe2ab;cursor:pointer;';
  close.addEventListener('click', () => bar.remove());
  bar.append(text, close);
  document.body.append(bar);
});
"#;

enum Notice {
    Waiting(Waiting),
    Ready {
        url: String,
        port: u16,
        /// the agent's key of this start, when it could be read
        key: Option<String>,
    },
    /// a page finished loading: it has to be given the key again
    Loaded,
    /// the panel asked for the Windows file chooser
    ChooseFiles,
    /// files chosen there, or dragged into the window
    Files(Vec<String>),
    ComeForward,
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(Some(0)).collect()
}

fn tell(text: &str) {
    let (text, title) = (wide(text), wide(TITLE));
    // SAFETY: both strings end in a zero and live until the call returns.
    unsafe {
        MessageBoxW(
            None,
            PCWSTR(text.as_ptr()),
            PCWSTR(title.as_ptr()),
            MB_OK | MB_ICONWARNING,
        );
    }
}

/// One manager per data folder: the names of the two kernel objects that carry that.
fn names(data_dir: &Path) -> (Vec<u16>, Vec<u16>) {
    let folder = std::path::absolute(data_dir).unwrap_or_else(|_| data_dir.to_owned());
    // FNV-1a: a short name that is the same for the same folder in every run
    let hash = folder
        .to_string_lossy()
        .to_lowercase()
        .bytes()
        .fold(0x811c_9dc5_u32, |hash, byte| {
            (hash ^ u32::from(byte)).wrapping_mul(0x0100_0193)
        });
    (
        wide(&format!("Local\\SelfStreamDeckManager-{hash:08x}")),
        wide(&format!("Local\\SelfStreamDeckManagerShow-{hash:08x}")),
    )
}

/// `None`: another manager of this folder is running and was asked to come forward. Otherwise the event it will be asked through.
fn only_one(data_dir: &Path) -> windows::core::Result<Option<HANDLE>> {
    let (mutex, event) = names(data_dir);
    // SAFETY: the names end in a zero; the handles are kept for the life of the process (the mutex) or returned (the event).
    unsafe {
        // the event first, so that whoever finds the mutex also finds it
        let show = CreateEventW(None, false, false, PCWSTR(event.as_ptr()))?;
        let _held = CreateMutexW(None, false, PCWSTR(mutex.as_ptr()))?;
        if GetLastError() == ERROR_ALREADY_EXISTS {
            // this copy was just started by the person, so it may pass the right to take the foreground on
            let _ = AllowSetForegroundWindow(ASFW_ANY);
            SetEvent(show)?;
            return Ok(None);
        }
        Ok(Some(show))
    }
}

fn is_elevated() -> bool {
    // SAFETY: the token handle is closed before returning; the buffer is exactly the structure asked for.
    unsafe {
        let mut token = HANDLE::default();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token).is_err() {
            return false;
        }
        let mut elevation = TOKEN_ELEVATION::default();
        let mut size = 0;
        let read = GetTokenInformation(
            token,
            TokenElevation,
            Some(std::ptr::from_mut(&mut elevation).cast()),
            std::mem::size_of::<TOKEN_ELEVATION>() as u32,
            &mut size,
        );
        let _ = CloseHandle(token);
        read.is_ok() && elevation.TokenIsElevated != 0
    }
}

/// Asks the agent until the panel can be shown, and keeps an eye on its address afterwards. `retry` cuts a wait short.
fn watch(data_dir: &Path, port: &AtomicU16, proxy: &EventLoopProxy<Notice>, retry: &Receiver<()>) {
    let mut shown = false;
    loop {
        let found = agent::read_config(data_dir);
        let (notice, pause) = match &found {
            None => (Notice::Waiting(Waiting::NoConfig), 1),
            Some(address) => match agent::ping(address) {
                Ok(()) => {
                    port.store(address.port, Ordering::Relaxed);
                    shown = true;
                    let ready = Notice::Ready {
                        url: agent::panel_url(address),
                        port: address.port,
                        key: agent::read_key(data_dir),
                    };
                    (ready, 3)
                }
                // asking often with a refused code would lock this PC out of its own agent
                Err(Waiting::Refused) => (Notice::Waiting(Waiting::Refused), 20),
                Err(waiting) => (Notice::Waiting(waiting), if shown { 3 } else { 1 }),
            },
        };
        if proxy.send_event(notice).is_err() {
            return; // the window is gone
        }
        let _ = retry.recv_timeout(Duration::from_secs(pause));
    }
}

pub fn run(options: Options) -> i32 {
    let show = match only_one(&options.data_dir) {
        Ok(Some(show)) => show,
        Ok(None) => return 0,
        Err(problem) => {
            tell(&format!(
                "O gerenciador não pôde abrir: {}",
                problem.message()
            ));
            return 1;
        }
    };
    if options.simulate_no_webview2 || wry::webview_version().is_err() {
        tell(NO_WEBVIEW2);
        return 1;
    }
    if !cfg!(debug_assertions) {
        // the browser takes switches from these, remote debugging among them: whoever sets them would drive the window
        let browser: Vec<_> = std::env::vars_os()
            .map(|(name, _)| name)
            .filter(|name| {
                name.to_string_lossy()
                    .to_uppercase()
                    .starts_with("WEBVIEW2_")
            })
            .collect();
        for name in browser {
            std::env::remove_var(name);
        }
    }

    let events = EventLoopBuilder::<Notice>::with_user_event().build();
    let mut window = WindowBuilder::new()
        .with_title(TITLE)
        .with_inner_size(LogicalSize::new(1280.0, 720.0))
        .with_min_inner_size(LogicalSize::new(720.0, 480.0));
    if options.background {
        window = window
            .with_focused(false)
            .with_position(PhysicalPosition::new(-20000, -20000));
    }
    let window = match window.build(&events) {
        Ok(window) => window,
        Err(problem) => {
            tell(&format!("O gerenciador não pôde abrir a janela: {problem}"));
            return 1;
        }
    };

    let port = Arc::new(AtomicU16::new(0));
    let (retry, retried) = mpsc::channel();
    // the browser's own files: in the data folder, which the person can write to (the program's folder is read-only)
    let mut context = WebContext::new(Some(options.data_dir.join("manager-webview")));
    let allowed = {
        let port = port.clone();
        move |url: &str| agent::may_show(url, Some(port.load(Ordering::Relaxed)).filter(|p| *p > 0))
    };
    let mut builder = WebViewBuilder::new_with_web_context(&mut context)
        .with_custom_protocol("ssd".into(), |_, _| {
            Response::builder()
                .header(CONTENT_TYPE, "text/html; charset=utf-8")
                .body(Cow::Borrowed(WAITING_PAGE))
                .expect("a fixed answer")
        })
        .with_url(OWN_PAGE)
        .with_navigation_handler(move |url| allowed(&url))
        .with_new_window_req_handler(|_, _| NewWindowResponse::Deny)
        .with_ipc_handler({
            let (proxy, port) = (events.create_proxy(), port.clone());
            move |message| match message.body().as_str() {
                "retry" => {
                    let _ = retry.send(());
                }
                // only the agent's own panel asks for files
                "pick-programs"
                    if agent::is_panel(
                        &message.uri().to_string(),
                        port.load(Ordering::Relaxed),
                    ) =>
                {
                    let _ = proxy.send_event(Notice::ChooseFiles);
                }
                _ => {}
            }
        })
        .with_drag_drop_handler({
            let proxy = events.create_proxy();
            move |event| {
                if let DragDropEvent::Drop { paths, .. } = event {
                    let paths = paths
                        .iter()
                        .map(|path| path.to_string_lossy().into_owned())
                        .collect();
                    let _ = proxy.send_event(Notice::Files(paths));
                }
                // never the browser's own way, which would open the file in place of the panel
                true
            }
        })
        .with_on_page_load_handler({
            let proxy = events.create_proxy();
            move |event, _| {
                if matches!(event, PageLoadEvent::Finished) {
                    let _ = proxy.send_event(Notice::Loaded);
                }
            }
        })
        .with_devtools(cfg!(debug_assertions));
    if let Some(debug_port) = options.debug_port {
        // wry's own defaults, which this call replaces, and the debugging port
        builder = builder.with_additional_browser_args(format!(
            "--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection --autoplay-policy=no-user-gesture-required --remote-debugging-port={debug_port}"
        ));
    }
    if options.simulate_elevated || is_elevated() {
        builder = builder.with_initialization_script(ELEVATED_NOTICE);
    }
    let webview = match builder.build(&window) {
        Ok(webview) => webview,
        Err(problem) => {
            tell(&format!(
                "O gerenciador não pôde abrir o navegador do Windows (WebView2): {problem}"
            ));
            return 1;
        }
    };

    let shown_port = port.clone();
    {
        let (proxy, data_dir) = (events.create_proxy(), options.data_dir.clone());
        std::thread::spawn(move || watch(&data_dir, &port, &proxy, &retried));
    }
    {
        let proxy = events.create_proxy();
        // a HANDLE is a plain number to Windows, and this one lives as long as the process
        let show = show.0 as isize;
        std::thread::spawn(move || {
            let show = HANDLE(show as *mut _);
            // SAFETY: the event is never closed.
            while unsafe { WaitForSingleObject(show, INFINITE) } == WAIT_OBJECT_0 {
                if proxy.send_event(Notice::ComeForward).is_err() {
                    return;
                }
            }
        });
    }

    let mut loaded: Option<String> = None;
    let (choosing, owner, files) = (
        Arc::new(AtomicBool::new(false)),
        window.hwnd(),
        events.create_proxy(),
    );
    // the port and the key of the agent on screen
    let mut permission: Option<(u16, String)> = None;
    let hand_over = |webview: &wry::WebView, permission: &Option<(u16, String)>| {
        let Some((port, key)) = permission else {
            return;
        };
        let Ok(url) = webview.url() else { return };
        if let Some(script) = agent::key_script(&url, *port, key) {
            let _ = webview.evaluate_script(&script);
        }
    };
    events.run(move |event, _, control| {
        *control = ControlFlow::Wait;
        match event {
            Event::WindowEvent {
                event: WindowEvent::CloseRequested,
                ..
            } => *control = ControlFlow::Exit,
            Event::UserEvent(Notice::Ready { url, port, key }) => {
                permission = key.map(|key| (port, key));
                if loaded.as_deref() != Some(url.as_str()) && webview.load_url(&url).is_ok() {
                    loaded = Some(url);
                } else {
                    // every few seconds: a restarted agent has a new key
                    hand_over(&webview, &permission);
                }
            }
            Event::UserEvent(Notice::Loaded) => hand_over(&webview, &permission),
            Event::UserEvent(Notice::ChooseFiles) => {
                // one chooser at a time
                if !choosing.swap(true, Ordering::Relaxed) {
                    let (choosing, files) = (choosing.clone(), files.clone());
                    std::thread::spawn(move || {
                        match chooser::choose_programs(owner) {
                            Ok(paths) => {
                                let _ = files.send_event(Notice::Files(paths));
                            }
                            Err(problem) => tell(&format!(
                                "Não foi possível abrir a escolha de arquivos: {}",
                                problem.message()
                            )),
                        }
                        choosing.store(false, Ordering::Relaxed);
                    });
                }
            }
            Event::UserEvent(Notice::Files(paths)) => {
                let url = webview.url().unwrap_or_default();
                if let Some(script) =
                    agent::files_script(&url, shown_port.load(Ordering::Relaxed), &paths)
                {
                    let _ = webview.evaluate_script(&script);
                }
            }
            Event::UserEvent(Notice::Waiting(waiting)) => {
                // once the panel is up it stays: it has its own notice for a PC that stops answering, and what was typed is kept
                if loaded.is_none() {
                    let _ = webview.evaluate_script(&format!(
                        "window.showWaiting && window.showWaiting('{}')",
                        waiting.id()
                    ));
                }
            }
            Event::UserEvent(Notice::ComeForward) => {
                window.set_visible(true);
                window.set_minimized(false);
                window.set_focus();
            }
            _ => {}
        }
    })
}
