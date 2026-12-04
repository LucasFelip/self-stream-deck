//! The apps the person added in the manager (`customApps` in `config.json`): what an entry may be, and how a hand-edited list is read.
//! Whether the file is there, and the shortcut and icon made for it, are the `TaskbarPort`'s business. The paths never leave the PC: only
//! the manager's routes show them.
use serde::Serialize;
use serde_json::Value;

pub const MAX_APPS: usize = 60;
pub const MAX_NAME: usize = 40;
pub const MAX_ARGS: usize = 1024;
/// What a Windows shortcut holds of a path.
pub const MAX_PATH: usize = 259;

/// One added app, as it is kept in the config.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CustomApp {
    /// `x` and 12 hex characters: never the id of a pinned shortcut
    pub id: String,
    pub name: String,
    /// the `.exe` or `.lnk` the person chose
    pub path: String,
    pub args: String,
    /// the "start in" folder; empty: the program's own
    pub cwd: String,
}

/// Why an app is refused; the word goes to the manager, which explains it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refusal {
    Path,
    Extension,
    Relative,
    Network,
    Missing,
    NotAFile,
    Name,
    Args,
    Folder,
    Limit,
    Duplicate,
}

impl Refusal {
    pub fn reason(self) -> &'static str {
        match self {
            Self::Path => "path",
            Self::Extension => "extension",
            Self::Relative => "relative",
            Self::Network => "network",
            Self::Missing => "missing",
            Self::NotAFile => "not-a-file",
            Self::Name => "name",
            Self::Args => "args",
            Self::Folder => "folder",
            Self::Limit => "limit",
            Self::Duplicate => "duplicate",
        }
    }

    pub fn message(self) -> &'static str {
        match self {
            Self::Path => "the path is empty, too long or has characters a path cannot have",
            Self::Extension => "only .exe and .lnk files can be added",
            Self::Relative => "the path must be complete, starting at the drive",
            Self::Network => "files on the network cannot be added",
            Self::Missing => "there is no file at this path",
            Self::NotAFile => "this path is a folder",
            Self::Name => "the name is 1 to 40 characters",
            Self::Args => "the arguments are up to 1024 characters, in one line",
            Self::Folder => "the start folder must be a folder of this PC",
            Self::Limit => "there are already 60 added apps",
            Self::Duplicate => "this program was already added with these arguments",
        }
    }
}

pub fn is_id(id: &str) -> bool {
    id.strip_prefix('x').is_some_and(|rest| {
        rest.len() == 12
            && rest
                .bytes()
                .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
    })
}

pub fn new_id() -> String {
    format!("x{}", crate::random::hex(6))
}

fn one_line(text: &str) -> bool {
    !text.chars().any(char::is_control)
}

/// A path as text: whether it points anywhere is asked to the PC.
pub fn check_path_text(path: &str) -> Result<(), Refusal> {
    let fits = !path.is_empty() && path.encode_utf16().count() <= MAX_PATH;
    (fits && one_line(path) && !path.contains('"'))
        .then_some(())
        .ok_or(Refusal::Path)
}

pub fn is_link(path: &str) -> bool {
    path.to_ascii_lowercase().ends_with(".lnk")
}

pub fn check_extension(path: &str) -> Result<(), Refusal> {
    (is_link(path) || path.to_ascii_lowercase().ends_with(".exe"))
        .then_some(())
        .ok_or(Refusal::Extension)
}

/// The name as it is kept (trimmed).
pub fn check_name(name: &str) -> Result<String, Refusal> {
    let name = name.trim();
    (!name.is_empty() && name.chars().count() <= MAX_NAME && one_line(name))
        .then(|| name.to_owned())
        .ok_or(Refusal::Name)
}

pub fn check_args(args: &str) -> Result<String, Refusal> {
    let args = args.trim();
    (args.encode_utf16().count() <= MAX_ARGS && one_line(args))
        .then(|| args.to_owned())
        .ok_or(Refusal::Args)
}

/// "C:\Tools\My Program.exe" is "My Program", cut to the longest name.
pub fn default_name(path: &str) -> String {
    let file = path.rsplit(['\\', '/']).next().unwrap_or(path);
    let stem = file.rsplit_once('.').map_or(file, |(stem, _)| stem).trim();
    let name: String = stem.chars().take(MAX_NAME).collect();
    if name.is_empty() {
        "App".to_owned()
    } else {
        name
    }
}

/// The same program asked in the same way (Windows paths have no case, and take either slash).
pub fn same_app(app: &CustomApp, path: &str, args: &str) -> bool {
    let plain = |p: &str| p.replace('/', "\\").to_lowercase();
    plain(&app.path) == plain(path) && app.args == args
}

fn entry(value: &Value) -> Option<CustomApp> {
    let text = |key: &str| match value.get(key) {
        None => Some(""),
        Some(v) => v.as_str(),
    };
    let id = text("id").filter(|id| is_id(id))?;
    let path = text("path")?;
    check_path_text(path).ok()?;
    check_extension(path).ok()?;
    let cwd = text("cwd")?;
    if !cwd.is_empty() {
        check_path_text(cwd).ok()?;
    }
    Some(CustomApp {
        id: id.to_owned(),
        name: check_name(text("name")?).ok()?,
        path: path.to_owned(),
        args: check_args(text("args")?).ok()?,
        cwd: cwd.to_owned(),
    })
}

/// The apps of the config, and how many entries were left out (broken, repeated or over the limit): a bad line never stops the agent.
pub fn parse(value: Option<&Value>) -> (Vec<CustomApp>, usize) {
    let list = match value {
        None => return (Vec::new(), 0),
        Some(Value::Array(list)) => list,
        Some(_) => return (Vec::new(), 1),
    };
    let mut apps: Vec<CustomApp> = Vec::new();
    for app in list.iter().filter_map(entry) {
        if apps.len() < MAX_APPS && !apps.iter().any(|kept| kept.id == app.id) {
            apps.push(app);
        }
    }
    let left_out = list.len() - apps.len();
    (apps, left_out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_new_id_is_never_a_pinned_shortcuts_id() {
        let (a, b) = (new_id(), new_id());
        assert!(is_id(&a) && is_id(&b) && a != b, "{a} {b}");
        assert!(!is_id(&crate::taskbar::id_of("01 Brave.lnk")));
        for bad in ["", "x", "xABCDEF012345", "x0123456789ab ", "y0123456789ab"] {
            assert!(!is_id(bad), "{bad}");
        }
    }

    #[test]
    fn the_texts_have_limits() {
        assert_eq!(check_name("  Meu app "), Ok("Meu app".to_owned()));
        assert!(check_name("").is_err() && check_name("   ").is_err());
        assert!(check_name(&"a".repeat(40)).is_ok());
        assert_eq!(check_name(&"a".repeat(41)), Err(Refusal::Name));
        assert!(check_args(&"a".repeat(1024)).is_ok());
        assert_eq!(check_args(&"a".repeat(1025)), Err(Refusal::Args));
        assert_eq!(check_args("a\nb"), Err(Refusal::Args));
        for bad in ["", "C:\\a\"b.exe", "C:\\a\nb.exe"] {
            assert_eq!(check_path_text(bad), Err(Refusal::Path), "{bad:?}");
        }
        assert!(check_path_text(&"a".repeat(260)).is_err());
        assert!(check_extension("C:\\A.EXE").is_ok() && check_extension("C:\\a.lnk").is_ok());
        for bad in [
            "C:\\a.url",
            "C:\\a.bat",
            "C:\\a",
            "https://x.com/a.exe.html",
        ] {
            assert_eq!(check_extension(bad), Err(Refusal::Extension), "{bad}");
        }
        assert_eq!(default_name("C:\\x\\My Program.exe"), "My Program");
        assert_eq!(
            default_name(&format!("C:\\{}.exe", "n".repeat(60))).len(),
            40
        );
        assert_eq!(default_name("C:\\.exe"), "App");
    }

    #[test]
    fn a_hand_edited_list_keeps_the_good_entries() {
        let good = |id: &str| json!({ "id": id, "name": "A", "path": "C:\\a.exe" });
        let list = json!([
            good("x000000000001"),
            "text",
            { "id": "x000000000002", "name": "B", "path": 3 },
            { "id": "x000000000003", "name": "", "path": "C:\\a.exe" },
            { "id": "../x", "name": "C", "path": "C:\\a.exe" },
            { "id": "x000000000004", "name": "D", "path": "C:\\a.bat" },
            good("x000000000001"),
            { "id": "x000000000005", "name": "E", "path": "C:\\e.lnk", "args": "-a", "cwd": "C:\\", "extra": 1 },
        ]);
        let (apps, left_out) = parse(Some(&list));
        assert_eq!(
            apps.iter().map(|a| a.id.as_str()).collect::<Vec<_>>(),
            ["x000000000001", "x000000000005"]
        );
        assert_eq!(left_out, 6);
        assert_eq!(apps[0].args, "");
        assert_eq!(parse(Some(&json!({}))), (Vec::new(), 1));
        assert_eq!(parse(None), (Vec::new(), 0));
        let many: Vec<Value> = (0..70).map(|n| good(&format!("x{n:012x}"))).collect();
        assert_eq!(parse(Some(&json!(many))).0.len(), MAX_APPS);
    }

    #[test]
    fn the_same_program_with_the_same_arguments_is_the_same_app() {
        let app = entry(
            &json!({ "id": "x000000000001", "name": "A", "path": "C:\\Dir\\a.exe", "args": "-x" }),
        )
        .unwrap();
        assert!(same_app(&app, "c:/dir/A.EXE", "-x"));
        assert!(!same_app(&app, "C:\\Dir\\a.exe", "-y"));
        assert!(!same_app(&app, "C:\\Dir\\b.exe", "-x"));
    }
}
