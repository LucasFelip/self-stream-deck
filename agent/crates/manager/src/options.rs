//! The command line.
use std::ffi::OsString;
use std::path::PathBuf;

pub const USAGE: &str = "usage: ssd-manager [--data-dir DIR]\n       ssd-manager --version";

#[derive(Debug, PartialEq, Eq)]
pub struct Options {
    /// Where the agent keeps `config.json`.
    pub data_dir: PathBuf,
    pub version: bool,
    /// The browser's remote debugging port (debug builds only: whoever reaches it controls the window).
    pub debug_port: Option<u16>,
    pub background: bool,
    pub simulate_elevated: bool,
    pub simulate_no_webview2: bool,
}

/// The same folder the agent uses: `SSD_DATA_DIR`, else `%APPDATA%\SelfStreamDeck`.
pub fn default_data_dir(chosen: Option<OsString>, appdata: Option<OsString>) -> PathBuf {
    chosen.map(PathBuf::from).unwrap_or_else(|| {
        appdata.map_or_else(
            || PathBuf::from("data"),
            |appdata| PathBuf::from(appdata).join("SelfStreamDeck"),
        )
    })
}

/// `debug`: whether this is a debug build, the only one that takes the options for the tests.
pub fn parse(
    args: impl IntoIterator<Item = String>,
    default_dir: PathBuf,
    debug: bool,
) -> Result<Options, String> {
    let mut options = Options {
        data_dir: default_dir,
        version: false,
        debug_port: None,
        background: false,
        simulate_elevated: false,
        simulate_no_webview2: false,
    };
    let mut args = args.into_iter();
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--data-dir" => {
                options.data_dir = args.next().ok_or("--data-dir needs a value")?.into();
            }
            "--version" => options.version = true,
            "--debug-port" if debug => {
                let value = args.next().ok_or("--debug-port needs a value")?;
                let port = value.parse::<u16>().ok().filter(|port| *port > 0);
                options.debug_port = Some(port.ok_or("--debug-port is a port number")?);
            }
            "--background" if debug => options.background = true,
            "--simulate-elevated" if debug => options.simulate_elevated = true,
            "--simulate-no-webview2" if debug => options.simulate_no_webview2 = true,
            other => return Err(format!("unknown argument: {other}")),
        }
    }
    Ok(options)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(args: &[&str], debug: bool) -> Result<Options, String> {
        parse(
            args.iter().map(|a| (*a).to_owned()),
            "default".into(),
            debug,
        )
    }

    #[test]
    fn the_data_folder_is_the_agents_unless_one_is_given() {
        assert_eq!(read(&[], false).unwrap().data_dir, PathBuf::from("default"));
        assert_eq!(
            read(&["--data-dir", "x"], false).unwrap().data_dir,
            PathBuf::from("x")
        );
        assert!(read(&["--data-dir"], false).is_err());
        assert_eq!(
            default_data_dir(None, Some("roaming".into())),
            PathBuf::from("roaming").join("SelfStreamDeck")
        );
        assert_eq!(
            default_data_dir(Some("chosen".into()), Some("roaming".into())),
            PathBuf::from("chosen")
        );
    }

    #[test]
    fn a_release_build_refuses_remote_debugging_and_the_other_test_options() {
        for args in [
            &["--debug-port", "9000"][..],
            &["--background"],
            &["--simulate-elevated"],
            &["--simulate-no-webview2"],
            &["--remote-debugging-port=9000"],
        ] {
            assert!(read(args, false).is_err(), "{args:?}");
        }
        assert_eq!(
            read(&["--debug-port", "9000"], true).unwrap().debug_port,
            Some(9000)
        );
        for bad in ["0", "70000", "x"] {
            assert!(read(&["--debug-port", bad], true).is_err(), "{bad}");
        }
    }
}
