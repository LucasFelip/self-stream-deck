//! The manager (`ssd-manager.exe`): a plain Windows window on the PC with the panel of the agent that is running here, so the keys can be
//! edited without typing an address or a code. It reads the port and the pairing code from the agent's data folder, runs without
//! administrator rights, and closing it leaves the agent alone.
//!
//!   ssd-manager [--data-dir DIR]
//!
//! A debug build also takes `--debug-port N` (the browser's remote debugging), `--background` (the window stays off the screen),
//! `--simulate-elevated` and `--simulate-no-webview2`, for the tests. A release build refuses all four.
// no console window behind the installed program
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
// outside Windows only the logic and its tests build
#![cfg_attr(not(windows), allow(dead_code))]

mod agent;
#[cfg(windows)]
mod chooser;
mod options;
#[cfg(windows)]
mod window;

fn main() {
    let default_dir = options::default_data_dir(
        std::env::var_os("SSD_DATA_DIR"),
        std::env::var_os("APPDATA"),
    );
    let options = match options::parse(
        std::env::args().skip(1),
        default_dir,
        cfg!(debug_assertions),
    ) {
        Ok(options) => options,
        Err(problem) => {
            eprintln!("{problem}\n{}", options::USAGE);
            std::process::exit(2);
        }
    };
    if options.version {
        println!("ssd-manager {}", env!("CARGO_PKG_VERSION"));
        return;
    }
    #[cfg(windows)]
    std::process::exit(window::run(options));
    #[cfg(not(windows))]
    {
        let _ = options;
        eprintln!("the manager only runs on Windows");
        std::process::exit(1);
    }
}
