//! The pinned taskbar shortcuts for the `TaskbarPort`: the `.lnk` files of the TaskBar folder are read through `IShellLinkW` (target,
//! arguments, icon location) and one 128 px PNG icon per shortcut is written to the icon folder. Same result as `scripts/taskbar.ps1`,
//! in-process and in a few milliseconds instead of 2.5 s of PowerShell. Differences, on purpose: the PNG bytes are the `png` crate's, so an
//! icon's version string differs from the one the Node agent made, and `wt.exe` (an alias with no icon) gets the icon of its shortcut file.
use std::ffi::c_void;
use std::path::{Path, PathBuf};

use ssd_core::custom::{is_link, CustomApp, Refusal};
use ssd_core::ports::{Adopted, PortError, PortResult, TaskbarPort};
use ssd_core::sha1::sha1_hex;
use ssd_core::taskbar::{id_of, manifest_executable, packaged_app, TaskbarItem};
use windows::core::{Interface, PCWSTR, PWSTR};
use windows::Win32::Foundation::{ERROR_INSUFFICIENT_BUFFER, ERROR_SUCCESS, HINSTANCE};
use windows::Win32::Graphics::Gdi::{
    CreateCompatibleDC, DeleteDC, DeleteObject, GetDIBits, GetObjectW, BITMAP, BITMAPINFO,
    BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS, HGDIOBJ,
};
use windows::Win32::Storage::FileSystem::{GetDriveTypeW, WIN32_FIND_DATAW};
use windows::Win32::Storage::Packaging::Appx::{
    GetPackagePathByFullName, GetPackagesByPackageFamily,
};
use windows::Win32::System::Com::{
    CoCreateInstance, IPersistFile, CLSCTX_ALL, STGM_READ, STGM_READWRITE,
};
use windows::Win32::System::Environment::ExpandEnvironmentStringsW;
use windows::Win32::UI::Shell::{ExtractAssociatedIconW, IShellLinkW, ShellLink};
use windows::Win32::UI::WindowsAndMessaging::{
    DestroyIcon, GetIconInfo, PrivateExtractIconsW, HICON, ICONINFO,
};

use crate::audio::com;

const ICON_SIZE: i32 = 128;

pub fn taskbar_dir() -> Option<PathBuf> {
    std::env::var_os("APPDATA").map(|appdata| {
        PathBuf::from(appdata).join(r"Microsoft\Internet Explorer\Quick Launch\User Pinned\TaskBar")
    })
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(Some(0)).collect()
}

fn text_of(buffer: &[u16]) -> String {
    let end = buffer.iter().position(|&c| c == 0).unwrap_or(buffer.len());
    String::from_utf16_lossy(&buffer[..end])
}

struct Shortcut {
    target: String,
    args: String,
    icon_location: String,
}

fn read_shortcut(path: &Path) -> Option<Shortcut> {
    com();
    unsafe {
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_ALL).ok()?;
        let file: IPersistFile = link.cast().ok()?;
        file.Load(PCWSTR(wide(&path.to_string_lossy()).as_ptr()), STGM_READ)
            .ok()?;
        let mut target = [0u16; 1024];
        let mut args = [0u16; 2048];
        let mut icon = [0u16; 1024];
        let mut index = 0i32;
        // an item without a file target (File Explorer, a shell: folder) just gives an empty path
        let _ = link.GetPath(&mut target, std::ptr::null_mut::<WIN32_FIND_DATAW>(), 0);
        let _ = link.GetArguments(&mut args);
        let _ = link.GetIconLocation(&mut icon, &mut index);
        Some(Shortcut {
            target: text_of(&target),
            args: text_of(&args),
            icon_location: text_of(&icon),
        })
    }
}

/// Writes a shortcut: a new one to `program`, or changes to the one already at `path`. Empty arguments or folder leave what is there.
fn write_shortcut(path: &Path, program: Option<&str>, args: &str, folder: &str) -> PortResult<()> {
    com();
    let failed = |e: windows::core::Error| PortError::Failed(e.message());
    let file_name = wide(&path.to_string_lossy());
    // SAFETY: every string is NUL-terminated and lives until the call that reads it returns; the COM objects are released on drop.
    unsafe {
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_ALL).map_err(failed)?;
        let file: IPersistFile = link.cast().map_err(failed)?;
        match program {
            Some(program) => link
                .SetPath(PCWSTR(wide(program).as_ptr()))
                .map_err(failed)?,
            None => file
                .Load(PCWSTR(file_name.as_ptr()), STGM_READWRITE)
                .map_err(failed)?,
        }
        if !args.is_empty() {
            link.SetArguments(PCWSTR(wide(args).as_ptr()))
                .map_err(failed)?;
        }
        if !folder.is_empty() {
            link.SetWorkingDirectory(PCWSTR(wide(folder).as_ptr()))
                .map_err(failed)?;
        }
        file.Save(PCWSTR(file_name.as_ptr()), true).map_err(failed)
    }
}

/// A packaged app is pinned as "explorer.exe shell:AppsFolder\…": its program is what gives the icon and tells whether it is open (the
/// shortcut itself still starts it, through Explorer).
fn resolved(shortcut: Shortcut) -> Shortcut {
    match packaged_app(&shortcut.target, &shortcut.args)
        .and_then(|(family, app)| packaged_program(&family, &app))
    {
        Some(program) => Shortcut {
            target: program.to_string_lossy().into_owned(),
            args: String::new(),
            ..shortcut
        },
        None => shortcut,
    }
}

/// The icon of a shortcut as PNG bytes: the one it names, else its target's, else Explorer's, else the one of the shortcut file.
fn shortcut_png(shortcut: &Shortcut, lnk: &Path) -> Option<Vec<u8>> {
    let named = expand(
        shortcut
            .icon_location
            .rsplit_once(',')
            .map_or(shortcut.icon_location.as_str(), |(path, _)| path),
    );
    let source = if !named.is_empty() && Path::new(&named).exists() {
        named
    } else if !shortcut.target.is_empty() {
        shortcut.target.clone()
    } else {
        PathBuf::from(std::env::var_os("WINDIR").unwrap_or_default())
            .join("explorer.exe")
            .to_string_lossy()
            .into_owned()
    };
    icon_png(&source).or_else(|| icon_png(&lnk.to_string_lossy()))
}

/// "C:\…" on a drive of this PC; not "\\server\…" nor a mapped network drive.
fn on_this_pc(path: &str) -> Result<(), Refusal> {
    const DRIVE_REMOTE: u32 = 4;
    if path.starts_with(r"\\") || path.starts_with("//") {
        return Err(Refusal::Network);
    }
    let bytes = path.as_bytes();
    let complete = bytes.len() >= 3
        && bytes[0].is_ascii_alphabetic()
        && bytes[1] == b':'
        && matches!(bytes[2], b'\\' | b'/');
    if !complete {
        return Err(Refusal::Relative);
    }
    let root = wide(&format!("{}:\\", char::from(bytes[0])));
    // SAFETY: `root` is NUL-terminated and outlives the call.
    if unsafe { GetDriveTypeW(PCWSTR(root.as_ptr())) } == DRIVE_REMOTE {
        return Err(Refusal::Network);
    }
    Ok(())
}

/// The folders where the packages of a family are installed for this user ("Claude_pzs8sxrjxfjjc" gives the folder of the version in use).
fn package_folders(family: &str) -> Vec<PathBuf> {
    let family = wide(family);
    let (mut count, mut length) = (0u32, 0u32);
    // SAFETY: `family` is NUL-terminated and outlives the calls. The first call only asks for sizes (no buffers); the second gets a
    // `names` array of `count` pointers and a `text` buffer of `length` UTF-16 units, exactly the sizes the first call reported, and the
    // pointers written to `names` point into `text`, which is alive while they are read. `GetPackagePathByFullName` is given a buffer
    // and its real length.
    unsafe {
        let sizes = GetPackagesByPackageFamily(
            PCWSTR(family.as_ptr()),
            &mut count,
            None,
            &mut length,
            PWSTR::null(),
        );
        if sizes != ERROR_INSUFFICIENT_BUFFER || count == 0 || length == 0 {
            return Vec::new();
        }
        let mut names = vec![PWSTR::null(); count as usize];
        let mut text = vec![0u16; length as usize];
        let filled = GetPackagesByPackageFamily(
            PCWSTR(family.as_ptr()),
            &mut count,
            Some(names.as_mut_ptr()),
            &mut length,
            PWSTR(text.as_mut_ptr()),
        );
        if filled != ERROR_SUCCESS {
            return Vec::new();
        }
        names
            .iter()
            .take(count as usize)
            .filter(|name| !name.is_null())
            .filter_map(|name| {
                let mut path = [0u16; 1024];
                let mut size = path.len() as u32;
                let found = GetPackagePathByFullName(
                    PCWSTR(name.as_ptr()),
                    &mut size,
                    PWSTR(path.as_mut_ptr()),
                );
                (found == ERROR_SUCCESS).then(|| PathBuf::from(text_of(&path)))
            })
            .collect()
    }
}

/// The program a packaged app's shortcut really starts (`...\WindowsApps\Claude_...\app\Claude.exe`), from the package's own manifest.
fn packaged_program(family: &str, app: &str) -> Option<PathBuf> {
    package_folders(family).into_iter().find_map(|folder| {
        let manifest = std::fs::read_to_string(folder.join("AppxManifest.xml")).ok()?;
        let program = folder.join(manifest_executable(&manifest, app)?);
        program.is_file().then_some(program)
    })
}

fn expand(text: &str) -> String {
    let source = wide(text);
    unsafe {
        let needed = ExpandEnvironmentStringsW(PCWSTR(source.as_ptr()), None) as usize;
        if needed == 0 {
            return text.to_owned();
        }
        let mut out = vec![0u16; needed];
        ExpandEnvironmentStringsW(PCWSTR(source.as_ptr()), Some(&mut out));
        text_of(&out)
    }
}

/// The picture of an icon handle as RGBA bytes.
unsafe fn pixels(icon: HICON) -> Option<(u32, u32, Vec<u8>)> {
    unsafe {
        let mut info = ICONINFO::default();
        GetIconInfo(icon, &mut info).ok()?;
        let release = |info: &ICONINFO| {
            if !info.hbmColor.is_invalid() {
                let _ = DeleteObject(HGDIOBJ(info.hbmColor.0));
            }
            if !info.hbmMask.is_invalid() {
                let _ = DeleteObject(HGDIOBJ(info.hbmMask.0));
            }
        };
        let mut bitmap = BITMAP::default();
        if info.hbmColor.is_invalid()
            || GetObjectW(
                HGDIOBJ(info.hbmColor.0),
                std::mem::size_of::<BITMAP>() as i32,
                Some(&mut bitmap as *mut BITMAP as *mut c_void),
            ) == 0
        {
            release(&info);
            return None;
        }
        let (width, height) = (bitmap.bmWidth, bitmap.bmHeight);
        let dc = CreateCompatibleDC(None);
        let mut header = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: width,
                biHeight: -height,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut color = vec![0u8; (width * height * 4) as usize];
        let got = GetDIBits(
            dc,
            info.hbmColor,
            0,
            height as u32,
            Some(color.as_mut_ptr() as *mut c_void),
            &mut header,
            DIB_RGB_COLORS,
        );
        // an icon without an alpha channel carries its shape in the mask (a bit per pixel: 1 is transparent)
        let has_alpha = color.chunks(4).any(|p| p[3] != 0);
        let mut mask = vec![0u8; (width * height * 4) as usize];
        let mask_ok = !has_alpha
            && !info.hbmMask.is_invalid()
            && GetDIBits(
                dc,
                info.hbmMask,
                0,
                height as u32,
                Some(mask.as_mut_ptr() as *mut c_void),
                &mut header,
                DIB_RGB_COLORS,
            ) != 0;
        let _ = DeleteDC(dc);
        release(&info);
        if got == 0 {
            return None;
        }
        for (index, pixel) in color.chunks_mut(4).enumerate() {
            pixel.swap(0, 2); // BGRA to RGBA
            if !has_alpha {
                pixel[3] = if mask_ok && mask[index * 4] != 0 {
                    0
                } else {
                    255
                };
            }
        }
        Some((width as u32, height as u32, color))
    }
}

fn encode_png(width: u32, height: u32, rgba: &[u8]) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    {
        let mut encoder = png::Encoder::new(&mut out, width, height);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        encoder.write_header().ok()?.write_image_data(rgba).ok()?;
    }
    Some(out)
}

/// A 128 px icon of a file (an exe, a dll, a document...), as PNG bytes.
fn icon_png(source: &str) -> Option<Vec<u8>> {
    if source.is_empty() || !Path::new(source).exists() {
        return None;
    }
    unsafe {
        let mut path = [0u16; 260];
        let units: Vec<u16> = source.encode_utf16().take(259).collect();
        path[..units.len()].copy_from_slice(&units);
        let mut handles = [HICON::default(); 1];
        let mut ids = [0u32; 1];
        let found = PrivateExtractIconsW(
            &path,
            0,
            ICON_SIZE,
            ICON_SIZE,
            Some(&mut handles),
            Some(ids.as_mut_ptr()),
            0,
        );
        let icon = if found >= 1 && !handles[0].is_invalid() {
            handles[0]
        } else {
            // the shell's own idea of "the icon of this file" (what the Node agent's second attempt used)
            let mut short = [0u16; 128];
            let units: Vec<u16> = source.encode_utf16().take(127).collect();
            short[..units.len()].copy_from_slice(&units);
            let mut index = 0u16;
            let icon = ExtractAssociatedIconW(HINSTANCE::default(), &mut short, &mut index);
            if icon.is_invalid() {
                return None;
            }
            icon
        };
        let result = pixels(icon).and_then(|(w, h, rgba)| encode_png(w, h, &rgba));
        let _ = DestroyIcon(icon);
        result
    }
}

/// Starts a program the way a click on its icon would, without the administrator rights of this agent: a shortcut of ours (which can
/// carry arguments) handed to Explorer.
pub fn open_as_user(shortcut: &Path, program: &Path, arguments: &str) -> PortResult<()> {
    let folder = program
        .parent()
        .map(|dir| dir.to_string_lossy().into_owned())
        .unwrap_or_default();
    let _ = std::fs::remove_file(shortcut);
    write_shortcut(
        shortcut,
        Some(&program.to_string_lossy()),
        arguments,
        &folder,
    )?;
    WindowsTaskbar.launch(&shortcut.to_string_lossy())
}

#[derive(Default)]
pub struct WindowsTaskbar;

impl TaskbarPort for WindowsTaskbar {
    fn launch(&self, lnk: &str) -> PortResult<()> {
        // explorer.exe makes the shortcut behave exactly like a click on the taskbar (arguments, "start in", elevation, shell: targets)
        std::process::Command::new("explorer.exe")
            .arg(lnk)
            .spawn()
            .map(|_| ())
            .map_err(|e| PortError::Failed(e.to_string()))
    }

    fn folder(&self) -> Option<PathBuf> {
        taskbar_dir()
    }

    fn inspect(&self, path: &str, folder: bool) -> Result<(), Refusal> {
        on_this_pc(path)?;
        match std::fs::metadata(path) {
            Err(_) => return Err(Refusal::Missing),
            Ok(found) if found.is_dir() != folder => return Err(Refusal::NotAFile),
            Ok(_) => {}
        }
        // a shortcut on this PC may still point at the network
        if !folder && is_link(path) {
            let target = read_shortcut(Path::new(path)).map(|s| s.target);
            if target.is_some_and(|target| target.starts_with(r"\\")) {
                return Err(Refusal::Network);
            }
        }
        Ok(())
    }

    fn adopt(&self, app: &CustomApp, lnk: &Path, icon: &Path) -> PortResult<Adopted> {
        let failed = |e: std::io::Error| PortError::Failed(e.to_string());
        let source = Path::new(&app.path);
        let there = source.is_file();
        if there {
            for file in [lnk, icon] {
                if let Some(dir) = file.parent() {
                    std::fs::create_dir_all(dir).map_err(failed)?;
                }
            }
            if is_link(&app.path) {
                // a copy of the person's shortcut, so what it carries (icon, "run as", app identity) comes along
                std::fs::copy(source, lnk).map_err(failed)?;
                if !app.args.is_empty() || !app.cwd.is_empty() {
                    write_shortcut(lnk, None, &app.args, &app.cwd)?;
                }
            } else {
                let own = source
                    .parent()
                    .map(|dir| dir.to_string_lossy().into_owned());
                let folder = if app.cwd.is_empty() {
                    own.unwrap_or_default()
                } else {
                    app.cwd.clone()
                };
                let _ = std::fs::remove_file(lnk);
                write_shortcut(lnk, Some(&app.path), &app.args, &folder)?;
            }
        }
        let shortcut = read_shortcut(lnk).map(resolved);
        if there {
            if let Some(png) = shortcut.as_ref().and_then(|s| shortcut_png(s, lnk)) {
                std::fs::write(icon, png).map_err(failed)?;
            }
        }
        let png = std::fs::read(icon).ok();
        Ok(Adopted {
            target: match shortcut {
                Some(shortcut) => shortcut.target,
                None if is_link(&app.path) => String::new(),
                None => app.path.clone(),
            },
            has_icon: png.is_some(),
            icon_hash: png.map(|bytes| sha1_hex(&bytes)),
        })
    }

    fn read(&self, icon_dir: &Path) -> PortResult<Vec<TaskbarItem>> {
        let Some(dir) = taskbar_dir() else {
            return Ok(Vec::new());
        };
        std::fs::create_dir_all(icon_dir).map_err(|e| PortError::Failed(e.to_string()))?;
        let Ok(entries) = std::fs::read_dir(&dir) else {
            return Ok(Vec::new());
        };
        let mut items = Vec::new();
        for entry in entries.filter_map(Result::ok) {
            let file = entry.file_name().to_string_lossy().into_owned();
            if !file.to_lowercase().ends_with(".lnk") || !entry.path().is_file() {
                continue;
            }
            let lnk = entry.path();
            let shortcut = read_shortcut(&lnk).unwrap_or(Shortcut {
                target: String::new(),
                args: String::new(),
                icon_location: String::new(),
            });
            let id = id_of(&file);
            let shortcut = resolved(shortcut);
            let png = shortcut_png(&shortcut, &lnk);
            let icon_hash = png.as_ref().map(|bytes| sha1_hex(bytes));
            let has_icon = match &png {
                Some(bytes) => std::fs::write(icon_dir.join(format!("{id}.png")), bytes).is_ok(),
                None => false,
            };
            items.push(TaskbarItem {
                id,
                file,
                lnk: lnk.to_string_lossy().into_owned(),
                target: shortcut.target,
                args: shortcut.args,
                has_icon,
                icon_hash: if has_icon { icon_hash } else { None },
            });
        }
        Ok(items)
    }
}

/// A silent `PWSTR` use so the import stays honest when the shell API changes.
#[allow(dead_code)]
fn _unused(_: PWSTR) {}

#[cfg(test)]
mod tests {
    use super::*;

    /// Reads this PC's real taskbar into a temp folder (a PC with nothing pinned is a fine answer).
    #[test]
    fn the_real_taskbar_reads_with_icons() {
        let icons = std::env::temp_dir().join(format!("ssd-icons-{}", std::process::id()));
        let items = WindowsTaskbar.read(&icons).expect("the taskbar reads");
        for item in &items {
            assert_eq!(item.id.len(), 10, "{}", item.file);
            assert_eq!(
                item.has_icon,
                icons.join(format!("{}.png", item.id)).exists()
            );
            if item.has_icon {
                let bytes = std::fs::read(icons.join(format!("{}.png", item.id))).unwrap();
                assert!(bytes.starts_with(&[0x89, b'P', b'N', b'G']));
            }
        }
        let _ = std::fs::remove_dir_all(&icons);
    }

    #[test]
    fn the_shortcut_made_to_open_a_program_as_the_person_carries_its_arguments() {
        let dir = std::env::temp_dir().join(format!("ssd open {}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let program = PathBuf::from(std::env::var_os("WINDIR").unwrap_or_default())
            .join(r"System32\wscript.exe");
        // SAFETY: takes nothing and only returns a handle.
        let desktop =
            !unsafe { windows::Win32::UI::WindowsAndMessaging::GetShellWindow() }.is_invalid();
        if !program.is_file() || !desktop {
            eprintln!("skipped: no wscript.exe or no desktop shell here");
            return;
        }
        let script = dir.join("mark.vbs");
        std::fs::write(
            &script,
            "CreateObject(\"Scripting.FileSystemObject\").CreateTextFile(WScript.Arguments(0), True).Write \"ok\"\r\n",
        )
        .unwrap();
        let marker = dir.join("marker with spaces.txt");
        let shortcut = dir.join("open.lnk");
        let arguments = format!(
            "//B //Nologo \"{}\" \"{}\"",
            script.display(),
            marker.display()
        );
        open_as_user(&shortcut, &program, &arguments).expect("Explorer starts");
        let made = read_shortcut(&shortcut).expect("a shortcut");
        assert!(
            made.target.eq_ignore_ascii_case(&program.to_string_lossy()),
            "{}",
            made.target
        );
        assert_eq!(made.args, arguments);
        let until = std::time::Instant::now() + std::time::Duration::from_secs(20);
        while !marker.is_file() && std::time::Instant::now() < until {
            std::thread::sleep(std::time::Duration::from_millis(200));
        }
        std::thread::sleep(std::time::Duration::from_millis(300));
        assert_eq!(std::fs::read_to_string(&marker).unwrap_or_default(), "ok");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn only_files_and_folders_of_this_pc_can_be_added() {
        let taskbar = WindowsTaskbar;
        let me = std::env::current_exe().unwrap();
        let (me, folder) = (me.to_string_lossy(), std::env::temp_dir());
        let folder = folder.to_string_lossy();
        assert_eq!(taskbar.inspect(&me, false), Ok(()));
        assert_eq!(taskbar.inspect(&folder, true), Ok(()));
        for (path, as_folder, refused) in [
            (&*me, true, Refusal::NotAFile),
            (&*folder, false, Refusal::NotAFile),
            (r"C:\no\such\program.exe", false, Refusal::Missing),
            (r"program.exe", false, Refusal::Relative),
            (r".\program.exe", false, Refusal::Relative),
            (r"C:program.exe", false, Refusal::Relative),
            (r"\Windows\explorer.exe", false, Refusal::Relative),
            (r"\\server\share\program.exe", false, Refusal::Network),
            (r"//server/share/program.exe", false, Refusal::Network),
            (r"\\?\C:\Windows\explorer.exe", false, Refusal::Network),
        ] {
            assert_eq!(taskbar.inspect(path, as_folder), Err(refused), "{path}");
        }
    }

    /// Adds a real, harmless program (a script host running a script that writes a file), starts it through Explorer as a tap does, and
    /// finds the file: the arguments and the start folder arrived. Skipped where there is no desktop shell to start things.
    #[test]
    fn an_added_program_starts_with_its_arguments_in_its_folder() {
        let host = PathBuf::from(std::env::var_os("WINDIR").unwrap_or_default())
            .join(r"System32\wscript.exe");
        // SAFETY: takes nothing and only returns a handle.
        let desktop =
            !unsafe { windows::Win32::UI::WindowsAndMessaging::GetShellWindow() }.is_invalid();
        if !host.is_file() || !desktop {
            eprintln!("skipped: no wscript.exe or no desktop shell here");
            return;
        }
        let dir = std::env::temp_dir().join(format!("ssd adopt {}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let work = dir.join("start in");
        std::fs::create_dir_all(&work).unwrap();
        let script = dir.join("mark.vbs");
        std::fs::write(
            &script,
            "Set f = CreateObject(\"Scripting.FileSystemObject\").CreateTextFile(\"marker.txt\", True)\r\nf.Write WScript.Arguments(0)\r\nf.Close\r\n",
        )
        .unwrap();
        let app = CustomApp {
            id: "x000000000001".into(),
            name: "Marker".into(),
            path: host.to_string_lossy().into_owned(),
            args: format!("//B //Nologo \"{}\" argumento-ok", script.display()),
            cwd: work.to_string_lossy().into_owned(),
        };
        let (lnk, icon) = (dir.join("app.lnk"), dir.join("app.png"));
        let adopted = WindowsTaskbar.adopt(&app, &lnk, &icon).expect("adopted");
        assert!(
            adopted.target.eq_ignore_ascii_case(&app.path),
            "{adopted:?}"
        );
        assert!(adopted.has_icon && std::fs::read(&icon).unwrap().starts_with(&[0x89, b'P']));
        WindowsTaskbar
            .launch(&lnk.to_string_lossy())
            .expect("explorer starts");
        let marker = work.join("marker.txt");
        let until = std::time::Instant::now() + std::time::Duration::from_secs(20);
        let mut written = String::new();
        while written.is_empty() && std::time::Instant::now() < until {
            std::thread::sleep(std::time::Duration::from_millis(200));
            written = std::fs::read_to_string(&marker).unwrap_or_default();
        }
        assert_eq!(written, "argumento-ok", "{}", marker.display());

        // a copy of a shortcut keeps its target and takes the new arguments; with the chosen file gone what was made stays
        let chosen = dir.join("chosen.lnk");
        std::fs::copy(&lnk, &chosen).unwrap();
        let from_link = CustomApp {
            id: "x000000000002".into(),
            path: chosen.to_string_lossy().into_owned(),
            args: String::new(),
            cwd: String::new(),
            ..app.clone()
        };
        let (copy, copy_icon) = (dir.join("copy.lnk"), dir.join("copy.png"));
        let first = WindowsTaskbar.adopt(&from_link, &copy, &copy_icon).unwrap();
        assert!(first.target.eq_ignore_ascii_case(&app.path), "{first:?}");
        std::fs::remove_file(&chosen).unwrap();
        assert_eq!(
            WindowsTaskbar.adopt(&from_link, &copy, &copy_icon).unwrap(),
            first
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_family_nobody_installed_has_no_folder_and_no_program() {
        assert!(package_folders("SelfStreamDeck.NoSuchPackage_0000000000000").is_empty());
        assert!(packaged_program("SelfStreamDeck.NoSuchPackage_0000000000000", "App").is_none());
    }
}
