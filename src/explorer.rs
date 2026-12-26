//! Blur and font of Windows itself. The app only collects the choice. A second,
//! elevated copy started with `ARGUMENT` makes the change and keeps a backup.
use super::{*, layout::{FIELD, RED, choose, primary, tr}};
use sha2::{Digest, Sha256};
use std::os::windows::process::CommandExt;
use windows_sys::Win32::{
    Foundation::{CloseHandle, ERROR_CANCELLED, ERROR_FILE_NOT_FOUND, GetLastError},
    Graphics::Gdi::*,
    System::Registry::*,
    System::Threading::{GetExitCodeProcess, INFINITE, WaitForSingleObject},
    UI::Shell::*,
};

pub const ARGUMENT: &str = "--explorer-look";
const DLL: &[u8] = include_bytes!("../ui/explorer/ExplorerBlurMica.dll");
const PIXEL: &[u8] = include_bytes!("../ui/explorer/PixelifySans.ttf");
/// Values of the Windows Fonts key that make up the interface font. Emoji,
/// symbols and icon fonts are left alone, without them buttons lose their icons.
const SEGOE: &[&str] = &[
    "Segoe UI (TrueType)",
    "Segoe UI Bold (TrueType)",
    "Segoe UI Bold Italic (TrueType)",
    "Segoe UI Italic (TrueType)",
    "Segoe UI Light (TrueType)",
    "Segoe UI Light Italic (TrueType)",
    "Segoe UI Semibold (TrueType)",
    "Segoe UI Semibold Italic (TrueType)",
    "Segoe UI Semilight (TrueType)",
    "Segoe UI Semilight Italic (TrueType)",
    "Segoe UI Black (TrueType)",
    "Segoe UI Black Italic (TrueType)",
    "Segoe UI Variable (TrueType)",
];
const REPLACED: &[&str] = &["Segoe UI", "Segoe UI Variable"];
/// Names classic apps ask for on top of those, always and with "everywhere" on.
const ALSO: &[&str] = &[
    "Segoe UI Light",
    "Segoe UI Semilight",
    "Segoe UI Semibold",
    "Segoe UI Black",
    "MS Shell Dlg",
    "MS Shell Dlg 2",
];
/// The value of the Windows Fonts key for the copies made by typeface.rs.
const COPIES: &str = "Game Addons everywhere (TrueType)";

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}
/// The registry keys in use. Tests point them at a scratch key.
struct Keys {
    root: HKEY,
    fonts: String,
    substitutes: String,
    own: String,
}
impl Keys {
    fn windows() -> Self {
        let nt = r"SOFTWARE\Microsoft\Windows NT\CurrentVersion";
        Self {
            root: HKEY_LOCAL_MACHINE,
            fonts: format!(r"{nt}\Fonts"),
            substitutes: format!(r"{nt}\FontSubstitutes"),
            own: r"SOFTWARE\Game Addons".into(),
        }
    }
    fn backup(&self) -> String {
        format!(r"{}\Font backup", self.own)
    }
    fn get(&self, key: &str, name: &str) -> Option<String> {
        let mut buf = [0u16; 1024];
        let mut size = size_of_val(&buf) as u32;
        let code = unsafe {
            RegGetValueW(
                self.root,
                wide(key).as_ptr(),
                wide(name).as_ptr(),
                RRF_RT_REG_SZ,
                std::ptr::null_mut(),
                buf.as_mut_ptr().cast(),
                &mut size,
            )
        };
        (code == 0).then(|| {
            let end = buf.iter().position(|c| *c == 0).unwrap_or(buf.len());
            String::from_utf16_lossy(&buf[..end])
        })
    }
    fn set(&self, key: &str, name: &str, value: &str) -> Result<()> {
        let data = wide(value);
        let code = unsafe {
            RegSetKeyValueW(
                self.root,
                wide(key).as_ptr(),
                wide(name).as_ptr(),
                REG_SZ,
                data.as_ptr().cast(),
                (data.len() * 2) as u32,
            )
        };
        if code == 0 { Ok(()) } else { Err(format!("{name}: {code}")) }
    }
    fn delete(&self, key: &str, name: &str) -> Result<()> {
        match unsafe { RegDeleteKeyValueW(self.root, wide(key).as_ptr(), wide(name).as_ptr()) } {
            0 | ERROR_FILE_NOT_FOUND => Ok(()),
            code => Err(format!("{name}: {code}")),
        }
    }
    fn put(&self, key: &str, name: &str, value: Option<String>) -> Result<()> {
        match value {
            Some(value) => self.set(key, name, &value),
            None => self.delete(key, name),
        }
    }
    /// Names that older versions of this app left alone.
    fn later(&self) -> Vec<(&str, &'static str)> {
        ALSO.iter().chain(typeface::APPS).map(|n| (self.substitutes.as_str(), *n)).collect()
    }
    fn originals(&self) -> Vec<(&str, &'static str)> {
        SEGOE
            .iter()
            .map(|n| (self.fonts.as_str(), *n))
            .chain(REPLACED.iter().map(|n| (self.substitutes.as_str(), *n)))
            .collect()
    }
    /// Uses `family` for the Windows interface. The first change saves what was there.
    fn use_font(&self, family: &str, everywhere: bool) -> Result<()> {
        let backup = self.backup();
        if self.get(&backup, "Saved more").is_none() {
            for (key, name) in self.later() {
                self.put(&backup, name, self.get(key, name))?;
            }
            self.set(&backup, "Saved more", "1")?;
        }
        if self.get(&backup, "Saved").is_none() {
            for (key, name) in self.originals() {
                self.put(&backup, name, self.get(key, name))?;
            }
            self.set(&backup, "Saved", "1")?;
        }
        let change = || {
            for name in REPLACED {
                self.set(&self.substitutes, name, family)?;
            }
            for name in SEGOE {
                self.set(&self.fonts, name, "")?;
            }
            for name in ALSO {
                self.set(&self.substitutes, name, family)?;
            }
            for name in typeface::APPS {
                if everywhere {
                    self.set(&self.substitutes, name, family)?;
                } else {
                    self.put(&self.substitutes, name, self.get(&backup, name))?;
                }
            }
            self.set(&self.own, "Font reach", if everywhere { "all" } else { "windows" })?;
            self.set(&self.own, "Font", family)
        };
        change().inspect_err(|_| {
            let _ = self.restore_font();
        })
    }
    fn restore_font(&self) -> Result<()> {
        let backup = self.backup();
        if self.get(&backup, "Saved more").is_some() {
            for (key, name) in self.later() {
                self.put(key, name, self.get(&backup, name))?;
            }
            self.delete(&backup, "Saved more")?;
        }
        self.delete(&self.own, "Font reach")?;
        if self.get(&backup, "Saved").is_none() {
            return Ok(());
        }
        for (key, name) in self.originals() {
            self.put(key, name, self.get(&backup, name))?;
        }
        self.delete(&self.own, "Font")?;
        // Windows updates may change the originals, so the next change saves them again.
        self.delete(&backup, "Saved")
    }
}

fn known(folder: u32) -> Result<PathBuf> {
    let mut buf = [0u16; 260];
    let code = unsafe {
        SHGetFolderPathW(std::ptr::null_mut(), folder as i32, std::ptr::null_mut(), 0, buf.as_mut_ptr())
    };
    let end = buf.iter().position(|c| *c == 0).unwrap_or(0);
    if code == 0 && end > 0 {
        Ok(String::from_utf16_lossy(&buf[..end]).into())
    } else {
        Err("folder".into())
    }
}
fn config(style: &str, dark: u8) -> Option<String> {
    let effect = match style {
        "clear" => 3,
        "frosted" => 1,
        _ => return None,
    };
    let alpha = u32::from(dark.min(100)) * 255 / 100;
    Some(format!(
        "[config]\r\neffect={effect}\r\nclearAddress=true\r\nclearBarBg=true\r\nclearWinUIBg=true\r\nshowLine=true\r\n\
         [light]\r\nr=255\r\ng=255\r\nb=255\r\na={alpha}\r\n[dark]\r\nr=0\r\ng=0\r\nb=0\r\na={alpha}\r\n"
    ))
}
fn register(dll: &Path, remove: bool) -> Result<()> {
    let mut cmd = engine::hidden(std::process::Command::new(
        known(CSIDL_SYSTEM)?.join("regsvr32.exe"),
    ));
    if remove {
        cmd.arg("/u");
    }
    let status = cmd.arg("/s").arg(dll).status().map_err(err)?;
    if status.success() { Ok(()) } else { Err(format!("regsvr32 {status}")) }
}
fn write_new(path: &Path, bytes: &[u8]) -> Result<()> {
    // Explorer keeps the file open, so an identical one stays.
    if fs::read(path).is_ok_and(|old| old == bytes) {
        return Ok(());
    }
    fs::write(path, bytes).map_err(err)
}
/// Open apps hear about it, new ones use it right away. The rest needs a restart.
fn announce_fonts() {
    use windows_sys::Win32::UI::WindowsAndMessaging::{HWND_BROADCAST, SendNotifyMessageW, WM_FONTCHANGE};
    unsafe { SendNotifyMessageW(HWND_BROADCAST, WM_FONTCHANGE, 0, 0) };
}
/// Takes the copies away again. Windows may hold the file until the next restart.
fn remove_copies(keys: &Keys, fonts: &Path) -> Result<()> {
    if let Some(name) = keys.get(&keys.fonts, COPIES).filter(|n| n.starts_with("GameAddons-")) {
        let file = fonts.join(name);
        keys.delete(&keys.fonts, COPIES)?;
        unsafe { RemoveFontResourceW(wide(&file.to_string_lossy()).as_ptr()) };
        let _ = fs::remove_file(&file);
    }
    Ok(())
}
/// Files of a font that was installed in Windows already.
fn installed_files(keys: &Keys, fonts: &Path, family: &str) -> Vec<Vec<u8>> {
    ["", " Bold", " Italic", " Bold Italic"]
        .iter()
        .filter_map(|style| {
            let name = format!("{family}{style}");
            let file = ["TrueType", "OpenType"]
                .iter()
                .find_map(|kind| keys.get(&keys.fonts, &format!("{name} ({kind})")))
                .filter(|f| !f.is_empty())?;
            fs::read(fonts.join(file)).ok()
        })
        .filter(|b| family_of(b).as_deref() == Some(family))
        .collect()
}
fn change(args: &[String]) -> Result<()> {
    let keys = Keys::windows();
    let args = args.iter().map(String::as_str).collect::<Vec<_>>();
    let folder = known(CSIDL_PROGRAM_FILES)?.join("Game Addons Explorer Blur");
    let dll = folder.join("ExplorerBlurMica.dll");
    match args.as_slice() {
        ["blur", "off"] => {
            if dll.is_file() {
                register(&dll, true)?;
            }
            keys.delete(&keys.own, "Blur")
        }
        ["blur", style, dark] => {
            let dark = dark.parse::<u8>().map_err(err)?;
            let config = config(style, dark).ok_or("style")?;
            fs::create_dir_all(&folder).map_err(err)?;
            write_new(&dll, DLL)?;
            write_new(&folder.join("config.ini"), config.as_bytes())?;
            write_new(
                &folder.join("ReadMe.txt"),
                include_bytes!("../ui/explorer/ExplorerBlurMica-ReadMe.txt"),
            )?;
            register(&dll, false)?;
            keys.set(&keys.own, "Blur", &format!("{style}:{dark}"))
        }
        ["font", "default"] => {
            keys.restore_font()?;
            remove_copies(&keys, &known(CSIDL_FONTS)?)?;
            announce_fonts();
            Ok(())
        }
        ["font", "use", family, reach, files @ ..] => {
            let everywhere = *reach == "all";
            let fonts = known(CSIDL_FONTS)?;
            let mut styles = vec![];
            for file in files {
                let bytes = fs::read(file).map_err(err)?;
                if family_of(&bytes).as_deref() != Some(*family) {
                    return Err("font".into());
                }
                let name = font_file(&bytes);
                write_new(&fonts.join(&name), &bytes)?;
                keys.set(&keys.fonts, &format!("Game Addons {name} (TrueType)"), &name)?;
                styles.push(bytes);
            }
            if files.is_empty() {
                styles = installed_files(&keys, &fonts, family);
            }
            // Some installed fonts can't be copied. Classic apps still get them.
            let copies = typeface::stand_in(&styles, family, everywhere);
            remove_copies(&keys, &fonts)?;
            keys.use_font(family, everywhere)?;
            if let Some(copies) = copies {
                let name = font_file(&copies).replace(".ttf", ".ttc");
                let file = fonts.join(&name);
                write_new(&file, &copies)?;
                keys.set(&keys.fonts, COPIES, &name)?;
                unsafe { AddFontResourceW(wide(&file.to_string_lossy()).as_ptr()) };
            }
            announce_fonts();
            Ok(())
        }
        _ => Err("arguments".into()),
    }
}
/// The elevated copy.
pub fn apply() -> i32 {
    let args = std::env::args().skip(2).collect::<Vec<_>>();
    change(&args).is_err() as i32
}

/// The family name Windows uses for a TTF or OTF file.
fn family_of(bytes: &[u8]) -> Option<String> {
    let face = ttf_parser::Face::parse(bytes, 0).ok()?;
    face.glyph_index('A')?;
    let names = face
        .names()
        .into_iter()
        .filter(|n| n.name_id == ttf_parser::name_id::FAMILY && n.is_unicode())
        .collect::<Vec<_>>();
    let name = names
        .iter()
        .find(|n| n.language_id == 0x0409)
        .or(names.first())?
        .to_string()?;
    // Longer names do not fit into LOGFONT, Windows would ignore them.
    let fits = !name.trim().is_empty() && name.encode_utf16().count() < 32;
    (fits && !name.contains(['"', '\\']) && !name.chars().any(char::is_control)).then_some(name)
}
fn font_file(bytes: &[u8]) -> String {
    let hash = Sha256::digest(bytes);
    let id = hash[..8].iter().map(|b| format!("{b:02x}")).collect::<String>();
    let ext = if bytes.starts_with(b"OTTO") { "otf" } else { "ttf" };
    format!("GameAddons-{id}.{ext}")
}

#[derive(Clone)]
struct Pack {
    family: String,
    files: Vec<PathBuf>,
}
fn packs(folder: &Path) -> Vec<Pack> {
    let mut out: Vec<Pack> = vec![];
    for file in fs::read_dir(folder).into_iter().flatten().flatten() {
        let path = file.path();
        let Some(family) = fs::read(&path).ok().and_then(|b| family_of(&b)) else {
            continue;
        };
        match out.iter_mut().find(|p| p.family == family) {
            Some(pack) => pack.files.push(path),
            None => out.push(Pack { family, files: vec![path] }),
        }
    }
    for pack in &mut out {
        // The regular style is the one to preview.
        pack.files.sort_by_key(|p| {
            !fs::read(p).is_ok_and(|b| ttf_parser::Face::parse(&b, 0).is_ok_and(|f| f.is_regular()))
        });
    }
    out.sort_by_key(|p| p.family.to_lowercase());
    out
}
fn add_file(path: &Path, folder: &Path, added: &mut Vec<String>) -> Result<()> {
    if fs::metadata(path).map_err(err)?.len() > 64 << 20 {
        return Ok(());
    }
    let bytes = fs::read(path).map_err(err)?;
    if let Some(family) = family_of(&bytes) {
        write_new(&folder.join(font_file(&bytes)), &bytes)?;
        added.push(family);
    }
    Ok(())
}
fn add_folder(from: &Path, folder: &Path, depth: usize, added: &mut Vec<String>) -> Result<()> {
    for entry in fs::read_dir(from).map_err(err)?.flatten() {
        let kind = entry.file_type().map_err(err)?;
        if kind.is_file() {
            add_file(&entry.path(), folder, added)?;
        } else if kind.is_dir() && depth < 8 {
            add_folder(&entry.path(), folder, depth + 1, added)?;
        }
    }
    Ok(())
}
/// Copies the fonts from TTF, OTF and ZIP files. Returns their family names.
fn import(sources: &[PathBuf], folder: &Path) -> Result<Vec<String>> {
    fs::create_dir_all(folder).map_err(err)?;
    let mut added = vec![];
    for source in sources {
        let zip = source.extension().is_some_and(|e| e.eq_ignore_ascii_case("zip"));
        if source.is_dir() {
            add_folder(source, folder, 0, &mut added)?;
        } else if zip {
            let tmp = tempfile::tempdir().map_err(err)?;
            // Part of Windows. It refuses paths that lead out of the folder.
            let status = engine::hidden(std::process::Command::new(
                known(CSIDL_SYSTEM)?.join("tar.exe"),
            ))
            .arg("-xf")
            .arg(source)
            .arg("-C")
            .arg(tmp.path())
            .args(["--include", "*.[tT][tT][fF]", "--include", "*.[oO][tT][fF]"])
            .status()
            .map_err(err)?;
            // It also fails when some pattern matches nothing. The files decide.
            let _ = status;
            add_folder(tmp.path(), folder, 0, &mut added)?;
        } else {
            add_file(source, folder, &mut added)?;
        }
    }
    added.sort();
    added.dedup();
    Ok(added)
}
fn installed() -> Vec<String> {
    unsafe extern "system" fn each(font: *const LOGFONTW, _: *const TEXTMETRICW, _: u32, out: isize) -> i32 {
        unsafe {
            let face = &(*font).lfFaceName;
            let end = face.iter().position(|c| *c == 0).unwrap_or(face.len());
            (*(out as *mut Vec<String>)).push(String::from_utf16_lossy(&face[..end]));
        }
        1
    }
    let mut out: Vec<String> = vec![];
    unsafe {
        let dc = GetDC(std::ptr::null_mut());
        let mut any: LOGFONTW = std::mem::zeroed();
        // Fonts with Latin letters only. Symbol fonts would make Windows unreadable.
        any.lfCharSet = ANSI_CHARSET;
        EnumFontFamiliesExW(dc, &any, Some(each), &mut out as *mut _ as isize, 0);
        ReleaseDC(std::ptr::null_mut(), dc);
    }
    out.retain(|n| !n.starts_with('@') && !n.starts_with("Segoe ") && !n.contains('"'));
    out.sort_by_key(|n| n.to_lowercase());
    out.dedup();
    out
}

fn elevate(args: &[&str]) -> Result<()> {
    let exe = std::env::current_exe().map_err(err)?;
    let line = std::iter::once(ARGUMENT)
        .chain(args.iter().copied())
        .map(|a| format!("\"{a}\""))
        .collect::<Vec<_>>()
        .join(" ");
    let (verb, file, line) = (wide("runas"), wide(&exe.to_string_lossy()), wide(&line));
    unsafe {
        let mut info: SHELLEXECUTEINFOW = std::mem::zeroed();
        info.cbSize = size_of::<SHELLEXECUTEINFOW>() as u32;
        info.fMask = SEE_MASK_NOCLOSEPROCESS;
        info.lpVerb = verb.as_ptr();
        info.lpFile = file.as_ptr();
        info.lpParameters = line.as_ptr();
        if ShellExecuteExW(&mut info) == 0 {
            return Err(if GetLastError() == ERROR_CANCELLED { "cancelled" } else { "failed" }.into());
        }
        if info.hProcess.is_null() {
            return Err("failed".into());
        }
        let mut code = 1;
        WaitForSingleObject(info.hProcess, INFINITE);
        GetExitCodeProcess(info.hProcess, &mut code);
        CloseHandle(info.hProcess);
        if code == 0 { Ok(()) } else { Err("failed".into()) }
    }
}
/// Explorer reads the blur when it starts. Windows usually starts it again by itself.
fn restart_explorer() {
    use windows_sys::Win32::UI::WindowsAndMessaging::FindWindowW;
    let Ok(system) = known(CSIDL_SYSTEM) else { return };
    let _ = engine::hidden(std::process::Command::new(system.join("taskkill.exe")))
        .args(["/F", "/IM", "explorer.exe"])
        .status();
    for _ in 0..12 {
        std::thread::sleep(Duration::from_millis(250));
        if !unsafe { FindWindowW(wide("Shell_TrayWnd").as_ptr(), std::ptr::null()) }.is_null() {
            return;
        }
    }
    if let Ok(windows) = known(CSIDL_WINDOWS) {
        let _ = std::process::Command::new(windows.join("explorer.exe"))
            .creation_flags(0x08000000)
            .spawn();
    }
}

const THEME: &str = r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize";
/// Dark mode of apps and of the taskbar, stored under `key` of the current user.
fn is_dark(key: &str) -> bool {
    ["AppsUseLightTheme", "SystemUsesLightTheme"].iter().all(|name| dark_value(key, name))
}
/// The Start menu and taskbar only follow the second one.
pub fn system_dark() -> bool {
    dark_value(THEME, "SystemUsesLightTheme")
}
fn dark_value(key: &str, name: &str) -> bool {
    let (mut value, mut size) = (1u32, 4u32);
    let code = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            wide(key).as_ptr(),
            wide(name).as_ptr(),
            RRF_RT_REG_DWORD,
            std::ptr::null_mut(),
            (&raw mut value).cast(),
            &mut size,
        )
    };
    code == 0 && value == 0
}
fn set_dark(key: &str, dark: bool) -> bool {
    let value = u32::from(!dark);
    ["AppsUseLightTheme", "SystemUsesLightTheme"].iter().all(|name| unsafe {
        RegSetKeyValueW(
            HKEY_CURRENT_USER,
            wide(key).as_ptr(),
            wide(name).as_ptr(),
            REG_DWORD,
            (&raw const value).cast(),
            4,
        ) == 0
    })
}
/// Open windows change their colors when they hear about it.
fn announce_theme() {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        HWND_BROADCAST, SMTO_ABORTIFHUNG, SendMessageTimeoutW, WM_SETTINGCHANGE,
    };
    std::thread::spawn(|| unsafe {
        SendMessageTimeoutW(
            HWND_BROADCAST,
            WM_SETTINGCHANGE,
            0,
            wide("ImmersiveColorSet").as_ptr() as isize,
            SMTO_ABORTIFHUNG,
            500,
            std::ptr::null_mut(),
        );
    });
}

#[derive(Default)]
pub struct Panel {
    loaded: bool,
    theme: bool,
    shell: shell_blur::Choice,
    terminal: terminal::Choice,
    /// Changed, but the slider is still being dragged.
    terminal_late: bool,
    style: String,
    dark: u8,
    font: String,
    blur_now: String,
    font_now: String,
    /// Also apps, websites and documents.
    everywhere: bool,
    reach_now: String,
    packs: Vec<Pack>,
    installed: Vec<String>,
    note: String,
    failed: bool,
    /// Which of its two screens was shown last: Font look or Theme.
    page: bool,
    job: Option<mpsc::Receiver<(bool, Result<()>)>>,
}
impl Panel {
    fn folder() -> PathBuf {
        dir().join("Fonts")
    }
    fn blur(&self) -> String {
        if self.style == "off" { "off".into() } else { format!("{}:{}", self.style, self.dark) }
    }
    fn refresh(&mut self) {
        let keys = Keys::windows();
        self.blur_now = keys.get(&keys.own, "Blur").unwrap_or("off".into());
        self.font_now = keys.get(&keys.own, "Font").unwrap_or_default();
        self.reach_now = keys.get(&keys.own, "Font reach").unwrap_or_default();
    }
    fn load(&mut self) {
        self.loaded = true;
        self.everywhere = true;
        self.dark = 45;
        self.style = "off".into();
        self.theme = is_dark(THEME);
        if cfg!(test) {
            self.style = "frosted".into();
            self.blur_now = "off".into();
            self.packs = vec![Pack { family: "Pixelify Sans".into(), files: vec![] }];
            self.font = "Pixelify Sans".into();
            return;
        }
        self.shell = shell_blur::Choice::load();
        self.terminal = terminal::Choice::load();
        let folder = Self::folder();
        if !folder.is_dir() && fs::create_dir_all(&folder).is_ok() {
            let _ = write_new(&folder.join(font_file(PIXEL)), PIXEL);
        }
        self.refresh();
        if let Some((style, dark)) = self.blur_now.split_once(':') {
            self.style = style.into();
            self.dark = dark.parse().unwrap_or(45);
        }
        self.font = self.font_now.clone();
        self.everywhere = self.reach_now != "windows";
        self.packs = packs(&folder);
        self.installed = installed();
    }
    fn say(&mut self, failed: bool, text: &str) {
        self.failed = failed;
        self.note = text.into();
    }
    fn start(&mut self, ctx: &Context, blur: bool, args: Vec<String>) {
        let (tx, rx) = mpsc::channel();
        let ctx = ctx.clone();
        self.note.clear();
        self.job = Some(rx);
        std::thread::spawn(move || {
            let out = elevate(&args.iter().map(String::as_str).collect::<Vec<_>>());
            if blur && out.is_ok() {
                restart_explorer();
            }
            let _ = tx.send((blur, out));
            ctx.request_repaint();
        });
    }
    fn add(&mut self, files: &[PathBuf], en: bool) {
        match import(files, &Self::folder()) {
            Ok(added) if !added.is_empty() => {
                self.packs = packs(&Self::folder());
                self.font = added[0].clone();
                let text = format!("{}: {}", tr(en, "Přidáno", "Added"), added.join(", "));
                self.say(false, &text);
            }
            Ok(_) => self.say(
                true,
                tr(
                    en,
                    "V souboru není použitelné písmo. Přidej TTF, OTF nebo ZIP s nimi.",
                    "No usable font in there. Add a TTF or OTF file, or a ZIP that contains them.",
                ),
            ),
            Err(e) => self.say(true, &e),
        }
    }
    /// A sample drawn in the selected font, when its file is known.
    fn sample(&self, ui: &mut Ui) {
        use eframe::egui::epaint::text::{FontInsert, FontPriority, InsertFontFamily};
        let bytes = match self.packs.iter().find(|p| p.family == self.font) {
            Some(pack) => match pack.files.first() {
                Some(file) => file.to_string_lossy().into_owned(),
                None => String::new(),
            },
            None => return,
        };
        let name = format!("sample {} {bytes}", self.font);
        let family = FontFamily::Name(name.as_str().into());
        if !ui.fonts(|f| f.families().contains(&family)) {
            let data = if bytes.is_empty() { Ok(PIXEL.to_vec()) } else { fs::read(&bytes) };
            if let Ok(data) = data
                && family_of(&data).is_some()
            {
                ui.ctx().add_font(FontInsert::new(
                    &name,
                    FontData::from_owned(data),
                    vec![InsertFontFamily { family, priority: FontPriority::Highest }],
                ));
                ui.ctx().request_repaint();
            }
            return;
        }
        Frame::new().fill(FIELD).inner_margin(10).corner_radius(6).show(ui, |ui| {
            ui.set_min_width((ui.available_width() - 2.).max(40.));
            let size = if controls::compact(ui) { 15. } else { 19. };
            ui.add(
                Label::new(
                    RichText::new("This PC  Downloads  New folder (2)  0123456789")
                        .font(FontId::new(size, family)),
                )
                .wrap(),
            );
        });
    }
    /// The tools Theme and Font look share the elevated copy, so also this panel.
    pub fn ui(&mut self, ui: &mut Ui, en: bool, font: bool) {
        let t = |cs, e| tr(en, cs, e);
        if !self.loaded {
            self.load();
        }
        if std::mem::replace(&mut self.page, font) != font {
            self.note.clear();
        }
        if let Some((blur, out)) = self.job.as_ref().and_then(|rx| rx.try_recv().ok()) {
            self.job = None;
            self.refresh();
            match out {
                Ok(()) if blur => self.say(false, t("Hotovo. Otevři Průzkumníka.", "Done. Open File Explorer to see it.")),
                Ok(()) => self.say(false, t("Hotovo. Nově otevřené aplikace ho už mají, zbytek po restartu počítače.", "Done. Apps you open now have it, the rest follows after a restart.")),
                Err(e) if e == "cancelled" => self.say(true, t("Nic se nezměnilo. Windows potřebuje tvé povolení.", "Nothing changed. Windows needs you to click Yes.")),
                Err(_) => self.say(true, t("Změna se nepovedla.", "Windows didn't accept the change. Try again.")),
            }
        }
        let idle = self.job.is_none();
        let run = if font { self.font_ui(ui, en, idle) } else { self.theme_ui(ui, en, idle) };
        if !idle {
            controls::hint(ui, t("Potvrď okno Windows…", "Click Yes in the Windows popup…"));
        } else if !self.note.is_empty() {
            ui.colored_label(if self.failed { RED } else { layout::green() }, &self.note);
        }
        if !font {
            controls::hint(ui, t(
                "Rozmazání Průzkumníka zajišťuje ExplorerBlurMica od Maplespe.",
                "File Explorer blur by ExplorerBlurMica, made by Maplespe.",
            ));
        }
        if let Some(args) = run
            && !cfg!(test)
        {
            self.start(ui.ctx(), !font, args);
        }
    }
    /// Both screens return what the elevated copy should do.
    fn theme_ui(&mut self, ui: &mut Ui, en: bool, idle: bool) -> Option<Vec<String>> {
        let t = |cs, e| tr(en, cs, e);
        let mut run = None;
        if ui.input(|i| i.viewport().focused == Some(true)) && !cfg!(test) {
            // Windows Settings may have changed it meanwhile.
            self.theme = is_dark(THEME);
        }
        if controls::switch(ui, &mut self.theme, t("Tmavý režim Windows", "Windows dark mode")) && !cfg!(test) {
            if set_dark(THEME, self.theme) {
                announce_theme();
            } else {
                self.say(true, t("Změna se nepovedla.", "Windows didn't accept the change. Try again."));
            }
        }
        ui.label(RichText::new(t("Průhlednost", "Transparent")).font(controls::font(14., true)));
        let before = self.shell.clone();
        controls::switch(ui, &mut self.shell.start, t("Rozmazání nabídky Start", "Start menu blur"));
        controls::switch(ui, &mut self.shell.taskbar, t("Rozmazání hlavního panelu", "Taskbar blur"));
        if self.shell.start || self.shell.taskbar {
            controls::number(ui, t("Síla barvy Startu a panelu (%)", "Start and taskbar tint (%)"), &mut self.shell.tint, 0, 100);
            controls::hint(ui, t(
                "Změna trvá pár sekund. Malá část Game Addons poběží na pozadí i po restartu počítače. Spořič energie rozmazání vypíná.",
                "Takes a few seconds. A small part of Game Addons keeps running in the background, also after a restart. Energy saver turns blur off.",
            ));
        }
        if self.shell != before && !cfg!(test) && self.shell.save(&before).is_err() {
            self.say(true, t("Změna se nepovedla.", "Windows didn't accept the change. Try again."));
        }
        let before = self.terminal.clone();
        choose(
            ui,
            "terminal-look",
            t("Terminál a PowerShell", "Terminal and PowerShell"),
            &mut self.terminal.style,
            &[
                ("off".into(), t("Vypnuto", "Off").into()),
                ("clear".into(), t("Čisté", "Clear").into()),
                ("frosted".into(), t("Matné", "Frosted").into()),
            ],
        );
        if self.terminal.style != "off" {
            controls::number(ui, t("Síla barvy terminálu (%)", "Terminal tint (%)"), &mut self.terminal.tint, 0, 100);
        }
        self.terminal_late |= self.terminal != before;
        // Terminal reloads its settings on each change, so once per drag is enough.
        if self.terminal_late && !cfg!(test) && !ui.input(|i| i.pointer.any_down()) {
            self.terminal_late = false;
            match self.terminal.apply() {
                Ok(()) => self.note.clear(),
                Err(e) if e == "missing" => self.say(true, t(
                    "Terminál Windows tu není. Nainstaluj ho nebo ho jednou otevři a zkus to znovu.",
                    "Couldn't find Windows Terminal. Install it or open it once, then try again.",
                )),
                Err(e) => {
                    // The file also holds the old values, even after half a change.
                    self.terminal = terminal::Choice::load();
                    let format = e == "format";
                    self.say(true, if format {
                        t("Nastavení Terminálu má chybu, proto se nic nezměnilo.", "Terminal's settings file has a mistake in it, so nothing was changed.")
                    } else {
                        t("Změna se nepovedla.", "Windows didn't accept the change. Try again.")
                    });
                }
            }
        }
        ui.add_enabled_ui(idle, |ui| {
            choose(
                ui,
                "explorer-blur",
                t("Rozmazání Průzkumníka", "File Explorer blur"),
                &mut self.style,
                &[
                    ("off".into(), t("Vypnuto", "Off").into()),
                    ("clear".into(), t("Čisté", "Clear").into()),
                    ("frosted".into(), t("Matné", "Frosted").into()),
                ],
            );
            if self.style == "frosted" {
                controls::number(ui, t("Síla barvy (%)", "Tint strength (%)"), &mut self.dark, 0, 100);
            }
            controls::hint(ui, t(
                "Okna Průzkumníka se zavřou, nejdřív nech doběhnout kopírování. Když padá, podrž při otevírání Esc a vypni to tady.",
                "File Explorer windows will close, so let any copying finish first. If it keeps crashing, hold Esc while opening it, then turn this off here.",
            ));
            if ui.add_enabled_ui(self.blur() != self.blur_now, |ui| {
                primary(ui, t("Použít rozmazání", "Apply blur"))
            }).inner {
                let mut args = vec!["blur".to_owned(), self.style.clone()];
                if self.style != "off" {
                    args.push(self.dark.to_string());
                }
                run = Some(args);
            }
        });
        run
    }
    fn font_ui(&mut self, ui: &mut Ui, en: bool, idle: bool) -> Option<Vec<String>> {
        let t = |cs, e| tr(en, cs, e);
        let dropped = ui.input(|i| {
            i.raw.dropped_files.iter().filter_map(|f| f.path.clone()).collect::<Vec<_>>()
        });
        if idle && !dropped.is_empty() {
            self.add(&dropped, en);
        }
        let mut run = None;
        ui.add_enabled_ui(idle, |ui| {
            let mut fonts = vec![(String::new(), t("Výchozí Windows", "Windows default").to_owned())];
            fonts.extend(self.packs.iter().map(|p| (p.family.clone(), p.family.clone())));
            for name in self.installed.iter().chain([&self.font_now]) {
                if !fonts.iter().any(|(k, _)| k == name) {
                    fonts.push((name.clone(), name.clone()));
                }
            }
            controls::dropdown(ui, "explorer-font", t("Písmo Windows", "Windows font"), &mut self.font, &fonts);
            self.sample(ui);
            let own = self.packs.iter().position(|p| p.family == self.font);
            let r = ui.allocate_space(vec2(
                ui.available_width(),
                if controls::compact(ui) { 34. } else { 40. },
            )).1;
            let (add, remove) = if own.is_some() {
                let half = (r.width() - 8.) / 2.;
                (r.with_max_x(r.left() + half), Some(r.with_min_x(r.right() - half)))
            } else {
                (r, None)
            };
            if controls::choice(ui, add, t("Přidat balíček písem", "Add font pack"), false).clicked()
                && let Some(files) = rfd::FileDialog::new()
                    .add_filter("TTF, OTF, ZIP", &["ttf", "otf", "zip"])
                    .pick_files()
            {
                self.add(&files, en);
            }
            if let (Some(rect), Some(i)) = (remove, own)
                && controls::choice(ui, rect, t("Odebrat ze seznamu", "Remove from list"), false).clicked()
            {
                for file in self.packs.remove(i).files {
                    let _ = fs::remove_file(file);
                }
                self.font = self.font_now.clone();
            }
            controls::switch(ui, &mut self.everywhere, t("I v aplikacích, na webu a v dokumentech", "Also in apps, websites and documents"));
            controls::hint(ui, t(
                "TTF, OTF nebo ZIP můžeš sem i přetáhnout. Dokumenty v Arialu, Calibri a podobných pak vypadají jinak i při tisku. Terminály, kód a weby či aplikace s vlastním písmem zůstanou.",
                "You can also drop a TTF, OTF or ZIP here. Documents in Arial, Calibri and similar fonts will look and print differently. Terminals, code, and sites or apps that bring their own font stay the same.",
            ));
            let reach = if self.everywhere { "all" } else { "windows" };
            let changed = self.font != self.font_now || !self.font.is_empty() && self.reach_now != reach;
            if ui.add_enabled_ui(changed, |ui| {
                primary(ui, t("Použít písmo", "Apply font"))
            }).inner {
                let mut args = vec!["font".to_owned()];
                if self.font.is_empty() {
                    args.push("default".into());
                } else {
                    args.extend(["use".to_owned(), self.font.clone(), reach.to_owned()]);
                    if let Some(pack) = self.packs.iter().find(|p| p.family == self.font) {
                        args.extend(pack.files.iter().map(|f| f.to_string_lossy().into_owned()));
                    }
                }
                run = Some(args);
            }
        });
        run
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn font_change_is_undone_exactly() {
        let base = format!(r"Software\QUANT-test-{}", uuid::Uuid::new_v4());
        let keys = Keys {
            root: HKEY_CURRENT_USER,
            fonts: format!(r"{base}\Fonts"),
            substitutes: format!(r"{base}\Substitutes"),
            own: format!(r"{base}\Own"),
        };
        let run = || -> Result<()> {
            keys.set(&keys.fonts, SEGOE[0], "segoeui.ttf")?;
            keys.set(&keys.fonts, SEGOE[1], "segoeuib.ttf")?;
            keys.set(&keys.fonts, "Segoe UI Emoji (TrueType)", "seguiemj.ttf")?;
            keys.restore_font()?;
            assert_eq!(keys.get(&keys.fonts, SEGOE[0]).as_deref(), Some("segoeui.ttf"));
            keys.set(&keys.substitutes, "MS Shell Dlg", "Microsoft Sans Serif")?;
            for (family, everywhere) in [("First", true), ("Second", false), ("Third", true)] {
                keys.use_font(family, everywhere)?;
                assert_eq!(keys.get(&keys.substitutes, "MS Shell Dlg").as_deref(), Some(family));
                assert_eq!(keys.get(&keys.substitutes, "Arial").as_deref(), everywhere.then_some(family));
                assert_eq!(keys.get(&keys.substitutes, "Segoe UI").as_deref(), Some(family));
                assert_eq!(keys.get(&keys.fonts, SEGOE[0]).as_deref(), Some(""));
                assert_eq!(keys.get(&keys.own, "Font").as_deref(), Some(family));
            }
            keys.restore_font()?;
            assert_eq!(keys.get(&keys.fonts, SEGOE[0]).as_deref(), Some("segoeui.ttf"));
            assert_eq!(keys.get(&keys.fonts, SEGOE[1]).as_deref(), Some("segoeuib.ttf"));
            assert_eq!(keys.get(&keys.fonts, SEGOE[2]), None);
            assert_eq!(keys.get(&keys.fonts, "Segoe UI Emoji (TrueType)").as_deref(), Some("seguiemj.ttf"));
            assert_eq!(keys.get(&keys.substitutes, "Segoe UI"), None);
            assert_eq!(keys.get(&keys.own, "Font"), None);
            assert_eq!(keys.get(&keys.substitutes, "MS Shell Dlg").as_deref(), Some("Microsoft Sans Serif"));
            assert_eq!(keys.get(&keys.substitutes, "Arial"), None);
            // A font set by an older version has no backup of the newer names yet.
            keys.use_font("Old", true)?;
            keys.delete(&keys.backup(), "Saved more")?;
            for (key, name) in keys.later() {
                keys.delete(key, name)?;
            }
            keys.set(&keys.substitutes, "MS Shell Dlg", "Microsoft Sans Serif")?;
            keys.use_font("New", true)?;
            keys.restore_font()?;
            assert_eq!(keys.get(&keys.fonts, SEGOE[0]).as_deref(), Some("segoeui.ttf"));
            assert_eq!(keys.get(&keys.substitutes, "MS Shell Dlg").as_deref(), Some("Microsoft Sans Serif"));
            Ok(())
        };
        let out = std::panic::catch_unwind(std::panic::AssertUnwindSafe(run));
        unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, wide(&base).as_ptr()) };
        out.unwrap().unwrap();
    }
    #[test]
    fn dark_mode_switches_both_ways() {
        let key = format!(r"Software\QUANT-test-{}", uuid::Uuid::new_v4());
        let before = is_dark(&key);
        let on = set_dark(&key, true) && is_dark(&key);
        let off = set_dark(&key, false) && !is_dark(&key);
        unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, wide(&key).as_ptr()) };
        assert!(!before && on && off);
    }
    #[test]
    fn font_packs_load_from_files_and_zips() {
        let root = tempfile::tempdir().unwrap();
        let (from, to) = (root.path().join("pack"), root.path().join("fonts"));
        fs::create_dir_all(from.join("inner")).unwrap();
        fs::write(from.join("inner/Pixel.TTF"), PIXEL).unwrap();
        fs::write(from.join("fake.ttf"), b"not a font").unwrap();
        fs::write(from.join("run.exe"), b"MZ").unwrap();
        let zip = root.path().join("pack.zip");
        let tar = known(CSIDL_SYSTEM).unwrap().join("tar.exe");
        let made = engine::hidden(std::process::Command::new(tar))
            .args(["-a", "-cf"]).arg(&zip).arg("-C").arg(&from).arg(".")
            .status().unwrap();
        assert!(made.success());
        assert_eq!(import(&[zip], &to).unwrap(), ["Pixelify Sans"]);
        assert_eq!(import(&[from.join("inner/Pixel.TTF")], &to).unwrap(), ["Pixelify Sans"]);
        assert!(import(&[from.join("fake.ttf")], &to).unwrap().is_empty());
        let list = packs(&to);
        assert_eq!((list.len(), list[0].files.len()), (1, 1));
        assert_eq!(fs::read_dir(&to).unwrap().count(), 1);
    }
    #[test]
    fn blur_settings_and_font_list() {
        assert!(config("clear", 45).unwrap().contains("effect=3"));
        assert!(config("frosted", 100).unwrap().contains("a=255"));
        assert!(config("other", 1).is_none());
        let fonts = installed();
        assert!(fonts.iter().any(|f| f == "Arial"));
        assert!(!fonts.iter().any(|f| f.starts_with("Segoe") || f == "Wingdings"));
    }
}
