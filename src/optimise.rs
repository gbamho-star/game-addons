//! Gaming settings of the current Windows user. Each one is shown as it is now,
//! needs no administrator and has its first value saved, so all can be undone.
use super::{*, layout::{RED, primary, tr}};
use std::collections::BTreeMap;
use windows_sys::Win32::{
    Foundation::ERROR_FILE_NOT_FOUND,
    System::{
        LibraryLoader::{GetProcAddress, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW},
        Registry::*,
    },
    UI::WindowsAndMessaging::*,
};
use windows_sys::core::GUID;

const RECORDING: [(&str, &str); 2] = [
    (r"System\GameConfigStore", "GameDVR_Enabled"),
    (r"Software\Microsoft\Windows\CurrentVersion\GameDVR", "AppCaptureEnabled"),
];
const GAME_MODE: (&str, &str) = (r"Software\Microsoft\GameBar", "AutoGameModeEnabled");
const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const APPROVED: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved";
const FASTEST: GUID = GUID::from_u128(0xded574b5_45a0_4f42_8737_46345c09c238);
const WEEK: Duration = Duration::from_secs(7 * 86400);

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}
fn get(key: &str, name: &str, kind: u32) -> Option<Vec<u8>> {
    let mut buf = [0u8; 256];
    let mut size = buf.len() as u32;
    let code = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            wide(key).as_ptr(),
            wide(name).as_ptr(),
            kind,
            std::ptr::null_mut(),
            buf.as_mut_ptr().cast(),
            &mut size,
        )
    };
    (code == 0).then(|| buf[..size as usize].to_vec())
}
fn put(key: &str, name: &str, kind: u32, value: Option<&[u8]>) -> bool {
    let (key, name) = (wide(key), wide(name));
    unsafe {
        match value {
            Some(v) => {
                RegSetKeyValueW(HKEY_CURRENT_USER, key.as_ptr(), name.as_ptr(), kind, v.as_ptr().cast(), v.len() as u32) == 0
            }
            None => matches!(
                RegDeleteKeyValueW(HKEY_CURRENT_USER, key.as_ptr(), name.as_ptr()),
                0 | ERROR_FILE_NOT_FOUND
            ),
        }
    }
}
fn number(key: &str, name: &str) -> Option<u32> {
    get(key, name, RRF_RT_REG_DWORD).and_then(|b| Some(u32::from_le_bytes(b.try_into().ok()?)))
}
fn values(key: &str) -> Vec<String> {
    let mut out = vec![];
    unsafe {
        let mut h = std::ptr::null_mut();
        if RegOpenKeyExW(HKEY_CURRENT_USER, wide(key).as_ptr(), 0, KEY_READ, &mut h) != 0 {
            return out;
        }
        for i in 0.. {
            let mut buf = [0u16; 512];
            let mut len = buf.len() as u32;
            if RegEnumValueW(h, i, buf.as_mut_ptr(), &mut len, std::ptr::null_mut(), std::ptr::null_mut(), std::ptr::null_mut(), std::ptr::null_mut()) != 0 {
                break;
            }
            out.push(String::from_utf16_lossy(&buf[..len as usize]));
        }
        RegCloseKey(h);
    }
    out
}

fn mouse() -> [i32; 3] {
    let mut v = [0; 3];
    unsafe { SystemParametersInfoW(SPI_GETMOUSE, 0, v.as_mut_ptr().cast(), 0) };
    v
}
fn set_mouse(mut v: [i32; 3]) -> bool {
    unsafe { SystemParametersInfoW(SPI_SETMOUSE, 0, v.as_mut_ptr().cast(), SPIF_UPDATEINIFILE | SPIF_SENDCHANGE) != 0 }
}
/// The power mode from Windows Settings. Older versions do not have it.
fn power_call(name: &[u8]) -> Option<unsafe extern "system" fn() -> isize> {
    unsafe {
        let lib = LoadLibraryExW(wide("powrprof.dll").as_ptr(), std::ptr::null_mut(), LOAD_LIBRARY_SEARCH_SYSTEM32);
        if lib.is_null() { None } else { GetProcAddress(lib, name.as_ptr()) }
    }
}
fn power() -> Option<u128> {
    unsafe {
        let call: unsafe extern "system" fn(*mut GUID) -> u32 =
            std::mem::transmute(power_call(b"PowerGetActualOverlayScheme\0")?);
        let mut g = GUID::from_u128(0);
        (call(&mut g) == 0).then(|| {
            (u128::from(g.data1) << 96)
                | (u128::from(g.data2) << 80)
                | (u128::from(g.data3) << 64)
                | u128::from(u64::from_be_bytes(g.data4))
        })
    }
}
fn set_power(mode: u128) -> bool {
    let Some(call) = power_call(b"PowerSetActiveOverlayScheme\0") else { return false };
    unsafe {
        let call: unsafe extern "system" fn(GUID) -> u32 = std::mem::transmute(call);
        call(GUID::from_u128(mode)) == 0
    }
}
fn fastest() -> u128 {
    let g = FASTEST;
    (u128::from(g.data1) << 96) | (u128::from(g.data2) << 80) | (u128::from(g.data3) << 64) | u128::from(u64::from_be_bytes(g.data4))
}

/// What was set before the first change.
#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Before {
    values: BTreeMap<String, Option<Vec<u8>>>,
    mouse: Option<[i32; 3]>,
    /// Kept as text, JSON numbers are too small for it.
    power: Option<String>,
}
impl Before {
    fn empty(&self) -> bool {
        self.values.is_empty() && self.mouse.is_none() && self.power.is_none()
    }
    fn change(&mut self, key: &str, name: &str, kind: u32, value: &[u8]) -> bool {
        let flag = if kind == REG_DWORD { RRF_RT_REG_DWORD } else { RRF_RT_REG_BINARY };
        self.values
            .entry(format!("{kind}|{key}|{name}"))
            .or_insert_with(|| get(key, name, flag));
        put(key, name, kind, Some(value))
    }
    /// Keeps whatever could not be restored, so it can be tried again.
    fn restore(&mut self) -> bool {
        self.values.retain(|id, old| {
            let mut parts = id.splitn(3, '|');
            let (Some(kind), Some(key), Some(name)) =
                (parts.next().and_then(|k| k.parse().ok()), parts.next(), parts.next())
            else {
                return false;
            };
            !put(key, name, kind, old.as_deref())
        });
        if self.mouse.is_some_and(set_mouse) {
            self.mouse = None;
        }
        if self.power.as_ref().is_some_and(|p| p.parse().is_ok_and(set_power)) {
            self.power = None;
        }
        self.empty()
    }
}

#[derive(Clone)]
struct Start {
    label: String,
    key: String,
    name: String,
    on: bool,
}
fn label(name: &str) -> String {
    let name = name.strip_suffix(".lnk").unwrap_or(name);
    for (start, nice) in [
        ("GoogleChromeAutoLaunch", "Google Chrome"),
        ("MicrosoftEdgeAutoLaunch", "Microsoft Edge"),
        ("GoogleDriveFS", "Google Drive"),
        ("RobloxPlayer", "Roblox"),
        ("Teams", "Microsoft Teams"),
        ("Game Addons blur", "Start menu and taskbar blur"),
    ] {
        if name.starts_with(start) {
            return nice.into();
        }
    }
    name.chars().take(48).collect()
}
fn starts(run: &str, approved: &str, folder: Option<&Path>) -> Vec<Start> {
    let mut out = vec![];
    let mut add = |sub: &str, name: String| {
        let key = format!(r"{approved}\{sub}");
        // Windows marks a disabled entry with an odd first byte.
        let on = get(&key, &name, RRF_RT_REG_BINARY).is_none_or(|b| b.first().is_none_or(|b| b & 1 == 0));
        out.push(Start { label: label(&name), key, name, on });
    };
    for name in values(run) {
        // Game Addons has its own switch in Settings.
        if name != "QUANT" && !name.is_empty() {
            add("Run", name);
        }
    }
    for file in folder.and_then(|f| fs::read_dir(f).ok()).into_iter().flatten().flatten() {
        let name = file.file_name().to_string_lossy().into_owned();
        if !name.eq_ignore_ascii_case("desktop.ini") {
            add("StartupFolder", name);
        }
    }
    out.sort_by_key(|s| s.label.to_lowercase());
    out
}

/// Files in `folder` that nobody changed for a week. Links are never followed.
fn old_files(folder: &Path, depth: usize, out: &mut Vec<(PathBuf, u64)>) {
    use std::os::windows::fs::MetadataExt;
    for entry in fs::read_dir(folder).into_iter().flatten().flatten() {
        let Ok(meta) = entry.metadata() else { continue };
        if meta.file_attributes() & 0x400 != 0 {
            continue;
        }
        if meta.is_dir() {
            if depth < 24 {
                old_files(&entry.path(), depth + 1, out);
            }
        } else {
            let old = |t: std::io::Result<std::time::SystemTime>| {
                t.is_ok_and(|t| t.elapsed().is_ok_and(|age| age > WEEK))
            };
            // Unpacked files keep their old date, so the time of arrival counts too.
            if old(meta.modified()) && old(meta.created()) {
                out.push((entry.path(), meta.len()));
            }
        }
    }
}
fn clean(files: &[(PathBuf, u64)]) -> u64 {
    files.iter().filter(|(path, _)| fs::remove_file(path).is_ok()).map(|(_, size)| size).sum()
}

enum Done {
    Found(Vec<(PathBuf, u64)>),
    Cleaned(u64),
}
#[derive(Default)]
pub struct Panel {
    before: Before,
    checked: Option<Instant>,
    game_mode: bool,
    no_recording: bool,
    fast: Option<bool>,
    raw_mouse: bool,
    starts: Vec<Start>,
    old: Option<Vec<(PathBuf, u64)>>,
    job: Option<mpsc::Receiver<Done>>,
    note: String,
    failed: bool,
}
impl Panel {
    fn refresh(&mut self) {
        if cfg!(test) {
            self.game_mode = true;
            self.fast = Some(false);
            self.starts = [("Discord", true), ("Google Chrome", true), ("Microsoft Teams", false)]
                .map(|(l, on)| Start { label: l.into(), key: String::new(), name: l.into(), on })
                .to_vec();
            self.old = Some(vec![(PathBuf::new(), 1_288_490_188)]);
            return;
        }
        // Game Mode is on until someone turns it off.
        self.game_mode = number(GAME_MODE.0, GAME_MODE.1) != Some(0);
        self.no_recording = RECORDING.iter().all(|(k, n)| number(k, n) == Some(0));
        self.fast = power().map(|p| p == fastest());
        self.raw_mouse = mouse()[2] == 0;
        let folder = std::env::var_os("APPDATA")
            .map(|p| PathBuf::from(p).join(r"Microsoft\Windows\Start Menu\Programs\Startup"));
        self.starts = starts(RUN, APPROVED, folder.as_deref());
    }
    fn background(&mut self, ctx: &Context, job: impl FnOnce() -> Done + Send + 'static) {
        let (tx, rx) = mpsc::channel();
        let ctx = ctx.clone();
        self.job = Some(rx);
        std::thread::spawn(move || {
            let _ = tx.send(job());
            ctx.request_repaint();
        });
    }
    fn scan(&mut self, ctx: &Context) {
        self.background(ctx, || {
            let mut files = vec![];
            old_files(&std::env::temp_dir(), 0, &mut files);
            Done::Found(files)
        });
    }
    fn set_game_mode(&mut self, on: bool) -> bool {
        self.before.change(GAME_MODE.0, GAME_MODE.1, REG_DWORD, &u32::from(on).to_le_bytes())
    }
    fn set_recording(&mut self, on: bool) -> bool {
        RECORDING
            .iter()
            .all(|(k, n)| self.before.change(k, n, REG_DWORD, &u32::from(on).to_le_bytes()))
    }
    fn set_fast(&mut self, on: bool) -> bool {
        if self.before.power.is_none() {
            self.before.power = power().map(|p| p.to_string());
        }
        set_power(if on { fastest() } else { 0 })
    }
    fn set_raw_mouse(&mut self, on: bool) -> bool {
        self.before.mouse.get_or_insert_with(mouse);
        // Windows' own default is 6, 10, 1.
        set_mouse(if on { [0; 3] } else { [6, 10, 1] })
    }
    fn set_start(&mut self, start: &Start, on: bool) -> bool {
        let mut value = [0u8; 12];
        value[0] = if on { 2 } else { 3 };
        self.before.change(&start.key, &start.name, REG_BINARY, &value)
    }
    /// Saves what to undo and shows how the change went.
    fn finish(&mut self, ok: bool, text: &str, en: bool) {
        let saved = write("optimiser", &self.before).is_ok();
        self.failed = !(ok && saved);
        self.note = if self.failed {
            tr(en, "Něco se nepodařilo změnit. Zkus to znovu.", "Windows didn't accept every change. Try again.").into()
        } else {
            text.into()
        };
        self.refresh();
    }
    pub fn ui(&mut self, ui: &mut Ui, en: bool) {
        let t = |cs, e| tr(en, cs, e);
        if self.checked.is_none() && !cfg!(test) {
            self.before = read("optimiser");
            self.scan(ui.ctx());
        }
        // Windows Settings can change these too.
        if self.checked.is_none_or(|at| at.elapsed() > Duration::from_secs(2)) {
            self.checked = Some(Instant::now());
            self.refresh();
        }
        match self.job.as_ref().and_then(|rx| rx.try_recv().ok()) {
            Some(Done::Found(files)) => {
                self.job = None;
                self.old = Some(files);
            }
            Some(Done::Cleaned(size)) => {
                self.failed = false;
                self.note = format!("{} {}", t("Uvolněno", "Freed"), share::bytes(size));
                self.scan(ui.ctx());
            }
            None => {}
        }
        let live = !cfg!(test);
        let ready = self.game_mode && self.no_recording && self.fast != Some(false);
        if ui
            .add_enabled_ui(!ready, |ui| {
                primary(ui, if ready { t("Optimalizováno", "Optimised") } else { t("Optimalizovat pro hry", "Optimise for gaming") })
            })
            .inner
            && live
        {
            let mut ok = self.set_game_mode(true);
            ok &= self.set_recording(false);
            if self.fast.is_some() {
                ok &= self.set_fast(true);
            }
            self.finish(ok, t("Hotovo.", "Done. Your PC is set up for gaming."), en);
        }
        if !self.note.is_empty() {
            ui.colored_label(if self.failed { RED } else { layout::green() }, &self.note);
        }
        let mut v = self.game_mode;
        if controls::setting(ui, &mut v, t("Herní režim", "Game Mode"), t("Windows dá přednost hře.", "Windows puts your game first."), false) && live {
            let ok = self.set_game_mode(v);
            self.finish(ok, "", en);
        }
        let mut v = self.no_recording;
        if controls::setting(ui, &mut v, t("Vypnout nahrávání Xboxu", "Turn off Xbox recording"), t("Nahrávání a klipy v Game Addons fungují dál.", "Recording and clips in Game Addons still work."), false) && live {
            let ok = self.set_recording(!v);
            self.finish(ok, "", en);
        }
        if let Some(mut v) = self.fast
            && controls::setting(ui, &mut v, t("Nejvyšší výkon", "Best performance"), t("Víc zatíží baterii a větráky.", "Uses more battery and can make fans louder."), false)
            && live
        {
            let ok = self.set_fast(v);
            self.finish(ok, "", en);
        }
        let mut v = self.raw_mouse;
        if controls::setting(ui, &mut v, t("Vypnout akceleraci myši", "Turn off mouse acceleration"), t("Stejný pohyb ruky, stejná vzdálenost. Hodí se na míření.", "The same hand movement always goes the same distance. Good for aiming."), false) && live {
            let ok = self.set_raw_mouse(v);
            self.finish(ok, "", en);
        }
        ui.add_space(if controls::compact(ui) { 4. } else { 12. });
        ui.label(RichText::new(t("Spouští se s Windows", "Starts with Windows")).font(controls::font(14., true)));
        controls::hint(ui, t("Vypni, co nepotřebuješ hned po zapnutí. Aplikace zůstanou nainstalované.", "Turn off what you don't need right away. The apps stay installed."));
        for start in self.starts.clone() {
            let mut on = start.on;
            let changed = ui
                .push_id((&start.key, &start.name), |ui| controls::switch(ui, &mut on, &start.label))
                .inner;
            if changed && live {
                let ok = self.set_start(&start, on);
                self.finish(ok, "", en);
            }
        }
        ui.add_space(if controls::compact(ui) { 4. } else { 12. });
        let size = self.old.as_ref().map(|f| f.iter().map(|f| f.1).sum::<u64>());
        let text = match size {
            _ if self.job.is_some() => t("Hledám…", "Checking…").to_owned(),
            Some(0) | None => t("Žádné staré dočasné soubory", "No old temporary files").to_owned(),
            Some(n) => format!("{} {}", t("Smazat dočasné soubory,", "Delete old temporary files,"), share::bytes(n)),
        };
        controls::hint(ui, t("Smaže natrvalo dočasné soubory starší než týden. Tohle vrátit nejde.", "Permanently deletes temporary files older than a week. This can't be undone."));
        if ui
            .add_enabled_ui(self.job.is_none() && size.unwrap_or(0) > 0, |ui| layout::action_cell(ui, &text, false))
            .inner
            && live
            && let Some(files) = self.old.take()
        {
            self.background(ui.ctx(), move || Done::Cleaned(clean(&files)));
        }
        if ui
            .add_enabled_ui(!self.before.empty() || !live, |ui| {
                layout::action_cell(ui, t("Vrátit všechna nastavení", "Undo all settings"), false)
            })
            .inner
            && live
        {
            let ok = self.before.restore();
            self.finish(ok, t("Vše je jako předtím.", "Everything is back to how it was."), en);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn settings_and_startup_are_undone_exactly() {
        let base = format!(r"Software\QUANT-test-{}", uuid::Uuid::new_v4());
        let (run, approved) = (format!(r"{base}\Run"), format!(r"{base}\Approved"));
        let list = format!(r"{approved}\Run");
        let out = std::panic::catch_unwind(|| {
            for name in ["Discord", "MicrosoftEdgeAutoLaunch_12", "QUANT"] {
                assert!(put(&run, name, REG_SZ, Some(&[0, 0])));
            }
            assert!(put(&list, "Discord", REG_BINARY, Some(&[2, 0, 0, 0, 9, 0, 0, 0, 0, 0, 0, 0])));
            assert!(put(&base, "Old", REG_DWORD, Some(&7u32.to_le_bytes())));
            let found = starts(&run, &approved, None);
            assert_eq!(found.iter().map(|s| (s.label.as_str(), s.on)).collect::<Vec<_>>(), [("Discord", true), ("Microsoft Edge", true)]);
            let mut p = Panel::default();
            for s in &found {
                assert!(p.set_start(s, false));
            }
            assert!(starts(&run, &approved, None).iter().all(|s| !s.on));
            for n in [0u32, 1] {
                assert!(p.before.change(&base, "Old", REG_DWORD, &n.to_le_bytes()));
                assert!(p.before.change(&base, "New", REG_DWORD, &n.to_le_bytes()));
            }
            assert_eq!(number(&base, "New"), Some(1));
            // It must survive closing the app.
            let text = serde_json::to_string(&p.before).unwrap();
            let mut before: Before = serde_json::from_str(&text).unwrap();
            assert!(before.restore());
            assert_eq!((number(&base, "Old"), number(&base, "New")), (Some(7), None));
            assert_eq!(get(&list, "Discord", RRF_RT_REG_BINARY).unwrap()[4], 9);
            assert_eq!(get(&list, "MicrosoftEdgeAutoLaunch_12", RRF_RT_REG_BINARY), None);
        });
        unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, wide(&base).as_ptr()) };
        out.unwrap();
    }
    #[test]
    fn only_old_temporary_files_are_listed() {
        let root = tempfile::tempdir().unwrap();
        fs::write(root.path().join("new.tmp"), b"new").unwrap();
        // Unpacked today, but dated long ago.
        let file = fs::File::create(root.path().join("unpacked.tmp")).unwrap();
        file.set_modified(std::time::SystemTime::now() - WEEK * 9).unwrap();
        let old = fs::File::create(root.path().join("old.tmp")).unwrap();
        let past = std::time::SystemTime::now() - WEEK * 2;
        use std::os::windows::fs::FileTimesExt;
        old.set_times(fs::FileTimes::new().set_modified(past).set_created(past)).unwrap();
        drop((file, old));
        let mut found = vec![];
        old_files(root.path(), 0, &mut found);
        assert_eq!(found.iter().map(|f| f.0.file_name().unwrap().to_owned()).collect::<Vec<_>>(), ["old.tmp"]);
        clean(&found);
        assert_eq!(fs::read_dir(root.path()).unwrap().count(), 2);
    }
    #[test]
    fn power_mode_can_be_read() {
        assert_eq!(format!("{:x}", fastest()), "ded574b545a04f42873746345c09c238");
        let _ = power();
    }
}
