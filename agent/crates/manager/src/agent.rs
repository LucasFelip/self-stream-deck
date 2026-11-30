//! The agent on this PC, as the manager sees it: its `config.json`, whether it answers, and which addresses the window may show.
use std::io::{Read, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpStream};
use std::path::Path;
use std::time::Duration;

use serde_json::Value;

/// The manager's own page, served from inside the executable (WebView2 shows a custom protocol `ssd` at this address).
pub const OWN_PAGE: &str = "http://ssd.localhost/";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Address {
    pub port: u16,
    pub token: String,
}

/// Why the panel cannot be shown yet. The words for each are in `waiting.html`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Waiting {
    /// No `config.json` with a pairing code yet: the agent never ran with this folder.
    NoConfig,
    /// Nothing answers on the agent's port.
    Down,
    /// Something answers there and refuses the code.
    Refused,
}

impl Waiting {
    pub fn id(self) -> &'static str {
        match self {
            Self::NoConfig => "no-config",
            Self::Down => "down",
            Self::Refused => "refused",
        }
    }
}

/// The port and the pairing code in the agent's `config.json`.
pub fn read_config(dir: &Path) -> Option<Address> {
    let text = std::fs::read_to_string(dir.join("config.json")).ok()?;
    let config: Value = serde_json::from_str(text.trim_start_matches('\u{feff}')).ok()?;
    let token = config.get("token")?.as_str().filter(|t| !t.is_empty())?;
    let port = match config.get("port") {
        None => 7878,
        Some(port) => u16::try_from(port.as_u64()?).ok()?,
    };
    Some(Address {
        port,
        token: token.to_owned(),
    })
}

/// The key the running agent wrote at start. Only hex gets through: it is put into a script of the page.
pub fn read_key(dir: &Path) -> Option<String> {
    let text = std::fs::read_to_string(dir.join("manager.key")).ok()?;
    let key = text.trim();
    ((32..=128).contains(&key.len()) && key.bytes().all(|b| b.is_ascii_hexdigit()))
        .then(|| key.to_owned())
}

/// What hands the key to the panel on screen, or nothing: only the agent's own address gets it. The panel listens for the event
/// (`web/src/features/manager`); sending it again changes nothing.
pub fn key_script(url: &str, port: u16, key: &str) -> Option<String> {
    is_panel(url, port).then(|| {
        format!("window.__ssdManagerKey='{key}';window.dispatchEvent(new Event('ssd-manager-key'))")
    })
}

/// Whether the page at this address is the agent's panel: the only one that may ask the window for things, or be told them.
pub fn is_panel(url: &str, port: u16) -> bool {
    url.starts_with(&format!("http://127.0.0.1:{port}/"))
}

/// What tells the panel on screen which files were chosen or dragged in, or nothing (`web/src/features/manager/bridge.ts` listens). The
/// paths travel as a JSON list, which is also a valid script value whatever characters a file name has.
pub fn files_script(url: &str, port: u16, paths: &[String]) -> Option<String> {
    (is_panel(url, port) && !paths.is_empty()).then(|| {
        let list = Value::from(paths.to_vec());
        format!("window.dispatchEvent(new CustomEvent('ssd-manager-files',{{detail:{list}}}))")
    })
}

/// Everything outside letters, digits and `-._~` as `%XX`.
fn encoded(text: &str) -> String {
    text.bytes()
        .map(|byte| {
            if byte.is_ascii_alphanumeric() || b"-._~".contains(&byte) {
                char::from(byte).to_string()
            } else {
                format!("%{byte:02X}")
            }
        })
        .collect()
}

/// The pairing link: the agent keeps the code in a cookie and takes it out of the address.
pub fn panel_url(address: &Address) -> String {
    format!(
        "http://127.0.0.1:{}/?token={}",
        address.port,
        encoded(&address.token)
    )
}

/// Whether the window may go to this address: the agent's own panel, or the manager's page. The slash after the port closes the tricks
/// (`:7878.evil.com`, `:7878@evil.com`).
pub fn may_show(url: &str, port: Option<u16>) -> bool {
    url == "about:blank"
        || url.starts_with(OWN_PAGE)
        || port.is_some_and(|port| url.starts_with(&format!("http://127.0.0.1:{port}/")))
}

/// Asks `/api/ping` on this PC.
pub fn ping(address: &Address) -> Result<(), Waiting> {
    let ask = || -> std::io::Result<String> {
        let target = SocketAddr::from((Ipv4Addr::LOCALHOST, address.port));
        let mut stream = TcpStream::connect_timeout(&target, Duration::from_secs(1))?;
        stream.set_read_timeout(Some(Duration::from_secs(2)))?;
        stream.set_write_timeout(Some(Duration::from_secs(2)))?;
        // a code with a line break would write headers of its own
        let token: String = address.token.chars().filter(|c| !c.is_control()).collect();
        // in one write: sent piece by piece, a server may answer and close before the last piece arrives
        let request = format!(
            "GET /api/ping HTTP/1.1\r\nHost: 127.0.0.1:{}\r\nX-Token: {token}\r\nConnection: close\r\n\r\n",
            address.port
        );
        stream.write_all(request.as_bytes())?;
        let mut first = [0u8; 12]; // "HTTP/1.1 200"
        stream.read_exact(&mut first)?;
        Ok(String::from_utf8_lossy(&first).into_owned())
    };
    match ask() {
        Ok(status) if status.ends_with("200") => Ok(()),
        Ok(status) if status.ends_with("401") || status.ends_with("429") => Err(Waiting::Refused),
        _ => Err(Waiting::Down),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;

    fn folder(name: &str, config: Option<&str>) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("ssd-manager-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        if let Some(config) = config {
            std::fs::write(dir.join("config.json"), config).unwrap();
        }
        dir
    }

    #[test]
    fn the_port_and_the_code_come_from_the_agents_config() {
        let at = |port, token: &str| {
            Some(Address {
                port,
                token: token.to_owned(),
            })
        };
        for (name, config, expected) in [
            (
                "full",
                Some("\u{feff}{\"token\":\"abc\",\"port\":7890}"),
                at(7890, "abc"),
            ),
            ("no-port", Some(r#"{"token":"abc"}"#), at(7878, "abc")),
            ("no-token", Some(r#"{"port":7890}"#), None),
            ("bad-port", Some(r#"{"token":"a","port":70000}"#), None),
            ("broken", Some("{ nope"), None),
            ("absent", None, None),
        ] {
            let dir = folder(name, config);
            assert_eq!(read_config(&dir), expected, "{name}");
            let _ = std::fs::remove_dir_all(&dir);
        }
    }

    #[test]
    fn only_a_hex_key_is_read_and_only_the_agents_page_gets_it() {
        let good = "0123456789abcdef".repeat(4);
        for (name, text, expected) in [
            ("key", good.clone(), Some(good.clone())),
            ("line", format!("{good}\r\n"), Some(good.clone())),
            ("short", "abc".to_owned(), None),
            ("script", format!("{}';alert(1);'", "a".repeat(40)), None),
            ("long", "a".repeat(129), None),
        ] {
            let dir = folder(name, None);
            std::fs::write(dir.join("manager.key"), text).unwrap();
            assert_eq!(read_key(&dir), expected, "{name}");
            let _ = std::fs::remove_dir_all(&dir);
        }
        assert_eq!(read_key(&folder("no-key", None)), None);
        let script = key_script("http://127.0.0.1:7890/", 7890, &good).unwrap();
        assert!(script.contains(&good) && script.contains("ssd-manager-key"));
        for other in [
            OWN_PAGE,
            "about:blank",
            "http://127.0.0.1:7891/",
            "https://example.com/",
        ] {
            assert_eq!(key_script(other, 7890, &good), None, "{other}");
        }
    }

    #[test]
    fn chosen_files_are_told_to_the_panel_alone_as_plain_data() {
        let paths = vec![
            r"C:\Program Files\App\app.exe".to_owned(),
            "C:\\x\\'); alert(1); ('\"\u{2028}.lnk".to_owned(),
        ];
        let script = files_script("http://127.0.0.1:7890/", 7890, &paths).unwrap();
        let list = script
            .strip_prefix("window.dispatchEvent(new CustomEvent('ssd-manager-files',{detail:")
            .and_then(|rest| rest.strip_suffix("}))"))
            .unwrap();
        assert_eq!(serde_json::from_str::<Vec<String>>(list).unwrap(), paths);
        assert_eq!(files_script("http://127.0.0.1:7890/", 7890, &[]), None);
        for other in [OWN_PAGE, "https://example.com/", "http://127.0.0.1:7891/"] {
            assert_eq!(files_script(other, 7890, &paths), None, "{other}");
        }
    }

    #[test]
    fn the_window_only_goes_to_the_agents_panel_and_its_own_page() {
        for allowed in [
            "http://127.0.0.1:7890/",
            "http://127.0.0.1:7890/?token=a",
            "http://127.0.0.1:7890/camera.html",
            "http://ssd.localhost/",
            "about:blank",
        ] {
            assert!(may_show(allowed, Some(7890)), "{allowed}");
        }
        for refused in [
            "https://example.com/",
            "http://127.0.0.1:7891/",
            "http://127.0.0.1:7890",
            "http://127.0.0.1:78901/",
            "http://127.0.0.1:7890.example.com/",
            "http://127.0.0.1:7890@example.com/",
            "http://localhost:7890/",
            "https://127.0.0.1:7890/",
            "http://ssd.localhost.example.com/",
            "file:///C:/Windows/win.ini",
            "data:text/html,x",
            "javascript:alert(1)",
        ] {
            assert!(!may_show(refused, Some(7890)), "{refused}");
        }
        assert!(
            !may_show("http://127.0.0.1:7890/", None),
            "no agent known yet"
        );
    }

    #[test]
    fn the_pairing_link_keeps_the_code_as_it_is() {
        let address = Address {
            port: 7890,
            token: "a b&c#d".to_owned(),
        };
        assert_eq!(
            panel_url(&address),
            "http://127.0.0.1:7890/?token=a%20b%26c%23d"
        );
    }

    #[test]
    fn a_ping_tells_an_agent_that_answers_from_one_that_refuses_or_is_not_there() {
        for (answer, expected) in [
            ("HTTP/1.1 200 OK", Ok(())),
            ("HTTP/1.1 401 Unauthorized", Err(Waiting::Refused)),
            ("HTTP/1.1 429 Too Many Requests", Err(Waiting::Refused)),
            ("HTTP/1.1 500 Internal Server Error", Err(Waiting::Down)),
        ] {
            let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
            let port = listener.local_addr().unwrap().port();
            let served = std::thread::spawn(move || {
                let (mut stream, _) = listener.accept().unwrap();
                let mut request = Vec::new();
                let mut chunk = [0u8; 512];
                while !request.ends_with(b"\r\n\r\n") {
                    let read = stream.read(&mut chunk).unwrap();
                    assert!(read > 0, "the request stopped halfway");
                    request.extend_from_slice(&chunk[..read]);
                }
                // in one write too: the ping reads the status and closes, and a later piece would find the connection reset
                let response = format!("{answer}\r\nContent-Length: 0\r\n\r\n");
                stream.write_all(response.as_bytes()).unwrap();
                String::from_utf8_lossy(&request).into_owned()
            });
            let address = Address {
                port,
                token: "abc\r\nX-Other: 1".to_owned(),
            };
            assert_eq!(ping(&address), expected, "{answer}");
            let request = served.join().unwrap();
            assert!(
                request.starts_with("GET /api/ping HTTP/1.1\r\n"),
                "{request}"
            );
            assert!(!request.contains("\r\nX-Other"), "{request}");
        }
        // a port nobody listens on
        let free = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let port = free.local_addr().unwrap().port();
        drop(free);
        let address = Address {
            port,
            token: "abc".to_owned(),
        };
        assert_eq!(ping(&address), Err(Waiting::Down));
    }
}
