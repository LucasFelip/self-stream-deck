//! The icon by the clock: what the agent is, how to open the manager and the panel, the pairing code, the log, and a way to quit. A thread of
//! its own with a hidden window and a message loop (the tray talks to that window); it ends with the process.
use std::ffi::c_void;
use std::path::{Path, PathBuf};

use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::UI::Shell::{
    ShellExecuteW, Shell_NotifyIconW, NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE,
    NOTIFYICONDATAW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreateIconFromResourceEx, CreatePopupMenu, CreateWindowExW, DefWindowProcW,
    DestroyMenu, DispatchMessageW, GetCursorPos, GetMessageW, MessageBoxW, PostMessageW,
    RegisterClassW, SetForegroundWindow, TrackPopupMenu, TranslateMessage, HICON, LR_DEFAULTCOLOR,
    MB_ICONINFORMATION, MB_OK, MF_SEPARATOR, MF_STRING, MSG, SW_SHOWNORMAL, TPM_RETURNCMD,
    TPM_RIGHTBUTTON, WINDOW_EX_STYLE, WINDOW_STYLE, WM_APP, WM_LBUTTONDBLCLK, WM_NULL,
    WM_RBUTTONUP, WNDCLASSW,
};

const ICON_PNG: &[u8] = include_bytes!("../../../../web/public/icons/icon-192.png");
const CALLBACK: u32 = WM_APP + 1;
const OPEN: usize = 1;
const CODE: usize = 2;
const LOG: usize = 3;
const QUIT: usize = 4;
const WEBHOOK: usize = 5;
const MANAGER: usize = 6;

/// What the menu needs to know.
#[derive(Clone)]
pub struct Info {
    pub port: u16,
    pub token: String,
    pub webhook_key: String,
    pub log: PathBuf,
    /// where the agent keeps its files: the manager reads the same ones
    pub data: PathBuf,
}

static INFO: std::sync::OnceLock<Info> = std::sync::OnceLock::new();

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(Some(0)).collect()
}

fn open(target: &str) {
    let target = wide(target);
    unsafe {
        ShellExecuteW(
            None,
            w!("open"),
            PCWSTR(target.as_ptr()),
            PCWSTR::null(),
            PCWSTR::null(),
            SW_SHOWNORMAL,
        );
    }
}

fn open_panel(info: &Info) {
    open(&format!(
        "http://127.0.0.1:{}/?token={}",
        info.port, info.token
    ));
}

/// What the manager is told: the data folder of this agent. A backslash before the closing quote would escape it.
fn manager_arguments(data: &Path) -> String {
    let folder = data.to_string_lossy();
    format!("--data-dir \"{}\"", folder.trim_end_matches('\\'))
}

/// The manager beside this program, opened as the person (never as administrator: files could not be dragged into it). Without it, the
/// panel in the browser.
fn open_manager(info: &Info) {
    let program = std::env::current_exe()
        .ok()
        .and_then(|exe| Some(exe.parent()?.join("ssd-manager.exe")))
        .filter(|program| program.is_file());
    let Some(program) = program else {
        tracing::warn!("ssd-manager.exe is not beside the agent: opening the panel instead");
        return open_panel(info);
    };
    let data = std::path::absolute(&info.data).unwrap_or_else(|_| info.data.clone());
    let opened = ssd_platform_windows::open_as_user(
        &data.join("manager.lnk"),
        &program,
        &manager_arguments(&data),
    );
    if let Err(problem) = opened {
        tracing::warn!("could not open the manager: {problem}");
        open_panel(info);
    }
}

fn show_webhook(info: &Info, owner: HWND) {
    let text = wide(&format!(
        "Chave dos webhooks:

{}

Ela abre só /api/hook/* (avisos, troca de página e valores no painel), nunca o resto do PC.

Exemplo:
curl -H \"Authorization: Bearer {}\" -d \"oi\" http://127.0.0.1:{}/api/hook/notify

Para trocar a chave: \"ssd.exe webhook --rotate\" e depois Sair (o agente volta sozinho).",
        info.webhook_key, info.webhook_key, info.port
    ));
    unsafe {
        MessageBoxW(
            owner,
            PCWSTR(text.as_ptr()),
            w!("Self Stream Deck"),
            MB_OK | MB_ICONINFORMATION,
        );
    }
}

fn show_code(info: &Info, owner: HWND) {
    let text = wide(&format!(
        "Código de pareamento (o mesmo que o celular já usa):\n\n{}\n\nEndereço neste PC:\nhttp://127.0.0.1:{}/?token={}\n\nNo celular: \"Endereço do PC…\" no menu do app, ou, pelo Wi-Fi, o link https que o comando \"ssd.exe pair\" mostra.",
        info.token, info.port, info.token
    ));
    unsafe {
        MessageBoxW(
            owner,
            PCWSTR(text.as_ptr()),
            w!("Self Stream Deck"),
            MB_OK | MB_ICONINFORMATION,
        );
    }
}

unsafe extern "system" fn procedure(
    window: HWND,
    message: u32,
    w_param: WPARAM,
    l_param: LPARAM,
) -> LRESULT {
    unsafe {
        if message == CALLBACK {
            let event = (l_param.0 & 0xffff) as u32;
            let Some(info) = INFO.get() else {
                return LRESULT(0);
            };
            if event == WM_LBUTTONDBLCLK {
                open_manager(info);
            } else if event == WM_RBUTTONUP {
                let menu = CreatePopupMenu().unwrap_or_default();
                let _ = AppendMenuW(menu, MF_STRING, MANAGER, w!("Abrir gerenciador"));
                let _ = AppendMenuW(menu, MF_STRING, OPEN, w!("Abrir painel"));
                let _ = AppendMenuW(menu, MF_STRING, CODE, w!("Mostrar código de pareamento"));
                let _ = AppendMenuW(menu, MF_STRING, WEBHOOK, w!("Mostrar chave de webhook"));
                let _ = AppendMenuW(menu, MF_STRING, LOG, w!("Abrir registro (log)"));
                let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
                let _ = AppendMenuW(menu, MF_STRING, QUIT, w!("Sair"));
                let mut at = POINT::default();
                let _ = GetCursorPos(&mut at);
                // the menu closes when the user clicks elsewhere only if its window has the foreground first
                let _ = SetForegroundWindow(window);
                let choice = TrackPopupMenu(
                    menu,
                    TPM_RETURNCMD | TPM_RIGHTBUTTON,
                    at.x,
                    at.y,
                    0,
                    window,
                    None,
                )
                .0 as usize;
                let _ = PostMessageW(window, WM_NULL, WPARAM(0), LPARAM(0));
                let _ = DestroyMenu(menu);
                match choice {
                    MANAGER => open_manager(info),
                    OPEN => open_panel(info),
                    CODE => show_code(info, window),
                    WEBHOOK => show_webhook(info, window),
                    LOG => open(&info.log.to_string_lossy()),
                    QUIT => std::process::exit(0), // the job object takes whatever the agent started with it
                    _ => {}
                }
            }
            return LRESULT(0);
        }
        DefWindowProcW(window, message, w_param, l_param)
    }
}

/// Starts the tray icon on a thread of its own.
pub fn start(info: Info) {
    let _ = INFO.set(info);
    std::thread::Builder::new()
        .name("tray".into())
        .spawn(|| unsafe {
            let class = w!("SelfStreamDeckTray");
            let window_class = WNDCLASSW {
                lpfnWndProc: Some(procedure),
                lpszClassName: class,
                ..Default::default()
            };
            if RegisterClassW(&window_class) == 0 {
                tracing::warn!("tray: could not register the window class");
            }
            // a window that is never shown: the tray sends its messages to it
            let window = match CreateWindowExW(
                WINDOW_EX_STYLE(0),
                class,
                w!("Self Stream Deck"),
                WINDOW_STYLE(0),
                0,
                0,
                0,
                0,
                None,
                None,
                None,
                None,
            ) {
                Ok(window) => window,
                Err(error) => {
                    tracing::warn!("tray: could not create the window: {error}");
                    return;
                }
            };
            let icon: HICON =
                CreateIconFromResourceEx(ICON_PNG, true, 0x0003_0000, 32, 32, LR_DEFAULTCOLOR)
                    .unwrap_or_default();
            let mut data = NOTIFYICONDATAW {
                cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
                hWnd: window,
                uID: 1,
                uFlags: NIF_ICON | NIF_MESSAGE | NIF_TIP,
                uCallbackMessage: CALLBACK,
                hIcon: icon,
                ..Default::default()
            };
            let tip: Vec<u16> = "Self Stream Deck".encode_utf16().collect();
            data.szTip[..tip.len()].copy_from_slice(&tip);
            if !Shell_NotifyIconW(NIM_ADD, &data).as_bool() {
                tracing::warn!("tray: Windows did not add the icon");
            }
            let mut message = MSG::default();
            while GetMessageW(&mut message, None, 0, 0).as_bool() {
                let _ = TranslateMessage(&message);
                DispatchMessageW(&message);
            }
            let _ = Shell_NotifyIconW(NIM_DELETE, &data);
        })
        .ok();
}

#[allow(dead_code)]
fn _unused(_: *const c_void) {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_manager_is_told_the_data_folder_in_quotes() {
        assert_eq!(
            manager_arguments(Path::new(
                r"C:\Users\Ana Maria\AppData\Roaming\SelfStreamDeck"
            )),
            r#"--data-dir "C:\Users\Ana Maria\AppData\Roaming\SelfStreamDeck""#
        );
        assert_eq!(
            manager_arguments(Path::new(r"D:\dados\")),
            r#"--data-dir "D:\dados""#
        );
    }
}
