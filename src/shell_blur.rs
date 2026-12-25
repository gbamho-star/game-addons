//! Blur of the Start menu and the taskbar. A copy of the app started with
//! `ARGUMENT` waits in the background and loads `shell-blur/blur.cpp` into the
//! two Windows processes, also after they restart. No administrator is needed.
use super::*;
use sha2::{Digest, Sha256};
use windows_sys::Win32::{
    Foundation::*,
    System::{
        LibraryLoader::{GetProcAddress, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW},
        Diagnostics::ToolHelp::*,
        Threading::*,
    },
    UI::WindowsAndMessaging::{FindWindowW, GetWindowThreadProcessId},
};
use windows_sys::core::{GUID, HRESULT, PCWSTR};

pub const ARGUMENT: &str = "--shell-blur";
const NAME: &str = "Game Addons blur";
const DLL: &[u8] = include_bytes!("../ui/explorer/GameAddonsBlur.dll");
const CLASS: GUID = GUID::from_u128(0x5b0c3c0e_6d0b_4f57_9e53_6b8f2b1c7a41);

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Choice {
    pub start: bool,
    pub taskbar: bool,
    pub tint: u8,
}
impl Default for Choice {
    fn default() -> Self {
        Self { start: false, taskbar: false, tint: 30 }
    }
}
impl Choice {
    pub fn load() -> Self {
        read("shell-blur")
    }
    /// Saves it and lets the background copy do the rest.
    pub fn save(&self, before: &Self) -> Result<()> {
        write("shell-blur", self)?;
        // The slider changes many times a second, the running copy reads the file.
        if (self.start, self.taskbar) == (before.start, before.taskbar) {
            return Ok(());
        }
        let exe = std::env::current_exe().map_err(err)?;
        if self.start || self.taskbar {
            system::set_autostart(NAME, Some(&format!("\"{}\" {ARGUMENT}", exe.display())))?;
        } else {
            system::set_autostart(NAME, None)?;
        }
        // Only one stays, a second one ends by itself.
        engine::hidden(std::process::Command::new(exe)).arg(ARGUMENT).spawn().map_err(err)?;
        Ok(())
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Part {
    Start,
    Taskbar,
}
/// Text the DLL reads. The last field is a log file, unused here.
fn order(part: Part, choice: &Choice, dark: bool) -> String {
    let mode = match part {
        Part::Start if choice.start => "start",
        Part::Taskbar if choice.taskbar => "taskbar",
        _ => "off",
    };
    format!("{mode}|{}|{}|", choice.tint.min(100), u8::from(dark))
}
fn process(part: Part) -> Option<u32> {
    unsafe {
        if part == Part::Taskbar {
            let window = FindWindowW(wide("Shell_TrayWnd").as_ptr(), std::ptr::null());
            let mut pid = 0;
            GetWindowThreadProcessId(window, &mut pid);
            return (!window.is_null() && pid != 0).then_some(pid);
        }
        let list = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if list == INVALID_HANDLE_VALUE {
            return None;
        }
        let mut entry: PROCESSENTRY32W = std::mem::zeroed();
        entry.dwSize = size_of::<PROCESSENTRY32W>() as u32;
        let mut found = None;
        let mut more = Process32FirstW(list, &mut entry);
        while more != 0 && found.is_none() {
            let end = entry.szExeFile.iter().position(|c| *c == 0).unwrap_or(0);
            if String::from_utf16_lossy(&entry.szExeFile[..end]).eq_ignore_ascii_case("StartMenuExperienceHost.exe") {
                found = Some(entry.th32ProcessID);
            }
            more = Process32NextW(list, &mut entry);
        }
        CloseHandle(list);
        found
    }
}
/// Puts the DLL where the Start menu, which runs in a sandbox, may read it.
fn unpack() -> Result<PathBuf> {
    let id = Sha256::digest(DLL)[..6].iter().map(|b| format!("{b:02x}")).collect::<String>();
    let folder = dir().join("Blur");
    let path = folder.join(format!("GameAddonsBlur-{id}.dll"));
    fs::create_dir_all(&folder).map_err(err)?;
    if !fs::read(&path).is_ok_and(|b| b == DLL) {
        fs::write(&path, DLL).map_err(err)?;
    }
    let windows = std::env::var_os("SystemRoot").ok_or("SystemRoot")?;
    let status = engine::hidden(std::process::Command::new(
        PathBuf::from(windows).join(r"System32\icacls.exe"),
    ))
    .arg(&path)
    .args(["/grant", "*S-1-15-2-1:(RX)", "/q"])
    .stdout(std::process::Stdio::null())
    .status()
    .map_err(err)?;
    if status.success() { Ok(path) } else { Err("icacls".into()) }
}
fn send(pid: u32, dll: &Path, order: &str) -> bool {
    type Start = unsafe extern "system" fn(PCWSTR, u32, PCWSTR, PCWSTR, GUID, PCWSTR) -> HRESULT;
    unsafe {
        let lib = LoadLibraryExW(wide("Windows.UI.Xaml.dll").as_ptr(), std::ptr::null_mut(), LOAD_LIBRARY_SEARCH_SYSTEM32);
        if lib.is_null() {
            return false;
        }
        let Some(call) = GetProcAddress(lib, c"InitializeXamlDiagnosticsEx".as_ptr().cast()) else {
            return false;
        };
        let call: Start = std::mem::transmute(call);
        let (dll, order) = (wide(&dll.to_string_lossy()), wide(order));
        // Each program that uses the diagnostics takes the next free number.
        for i in 1..=20 {
            let name = wide(&format!("VisualDiagConnection{i}"));
            let code = call(name.as_ptr(), pid, std::ptr::null(), dll.as_ptr(), CLASS, order.as_ptr());
            if code != (0x8007_0000u32 | ERROR_NOT_FOUND) as i32 {
                return code >= 0;
            }
        }
        false
    }
}

/// What was last sent to one of the two processes.
#[derive(Default)]
struct Target {
    pid: u32,
    found: Option<Instant>,
    changed: Option<Instant>,
    sent: String,
    tries: u8,
    /// Sent a second time, in case the first came before the window was drawn.
    twice: bool,
    crashes: u8,
}
impl Target {
    /// The order to send now, if any.
    fn next(&mut self, pid: Option<u32>, order: &str, now: Instant) -> Option<String> {
        let pid = pid?;
        if pid != self.pid {
            // Gone soon after a change, so the blur may be the reason.
            let quick = self.changed.is_some_and(|t| now.duration_since(t) < Duration::from_secs(30));
            let used = !self.sent.is_empty() && !self.sent.starts_with("off");
            self.crashes = if quick && used { self.crashes + 1 } else { 0 };
            *self = Self { pid, found: Some(now), crashes: self.crashes, ..Default::default() };
        }
        // A new process needs a moment to draw its window.
        let ready = self.found.is_some_and(|t| now.duration_since(t) >= Duration::from_secs(3));
        let clean = self.sent.is_empty() && order.starts_with("off");
        let late = self.found.is_some_and(|t| now.duration_since(t) >= Duration::from_secs(12));
        let again = late && !self.twice && !order.starts_with("off");
        self.twice |= late;
        (ready && !clean && (self.sent != order || again) && self.tries < 5).then(|| order.to_owned())
    }
    fn done(&mut self, order: String, ok: bool, now: Instant) {
        if ok {
            (self.sent, self.tries, self.changed) = (order, 0, Some(now));
        } else {
            self.tries += 1;
        }
    }
}
/// The background copy. Ends once both parts are turned off.
pub fn run() -> i32 {
    unsafe {
        let one = CreateMutexW(std::ptr::null(), 1, wide("Local\\GameAddonsShellBlur").as_ptr());
        if one.is_null() || GetLastError() == ERROR_ALREADY_EXISTS {
            return 0;
        }
    }
    let Ok(dll) = unpack() else { return 1 };
    let parts = [Part::Start, Part::Taskbar];
    let mut targets = [Target::default(), Target::default()];
    let mut off = 0;
    loop {
        let mut choice = Choice::load();
        let dark = explorer::system_dark();
        for (part, target) in parts.into_iter().zip(&mut targets) {
            let order = order(part, &choice, dark);
            let Some(next) = target.next(process(part), &order, Instant::now()) else { continue };
            if target.crashes >= 2 {
                // Better no blur than a taskbar that keeps closing.
                match part {
                    Part::Start => choice.start = false,
                    Part::Taskbar => choice.taskbar = false,
                }
                let _ = write("shell-blur", &choice);
                target.crashes = 0;
                continue;
            }
            // A copy that starts only to turn things off sends it too.
            let ok = send(target.pid, &dll, &next);
            target.done(next, ok, Instant::now());
        }
        // Stays a little longer, in case it is turned on again.
        off = if choice.start || choice.taskbar { 0 } else { off + 1 };
        if off > 5 {
            let _ = system::set_autostart(NAME, None);
            return 0;
        }
        std::thread::sleep(Duration::from_secs(1));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn orders_follow_the_choice() {
        let on = Choice { start: true, taskbar: false, tint: 200 };
        assert_eq!(order(Part::Start, &on, true), "start|100|1|");
        assert_eq!(order(Part::Taskbar, &on, false), "off|100|0|");
        assert_eq!(serde_json::from_str::<Choice>("{}").unwrap(), Choice::default());
        assert!(DLL.starts_with(b"MZ"));
    }
    #[test]
    fn sends_once_and_again_after_a_restart() {
        let start = Instant::now();
        let at = |s| start + Duration::from_secs(s);
        let mut t = Target::default();
        assert_eq!(t.next(None, "start", at(0)), None);
        assert_eq!(t.next(Some(1), "start", at(0)), None);
        assert_eq!(t.next(Some(1), "off", at(4)), None);
        let order = t.next(Some(1), "start", at(4)).unwrap();
        t.done(order, true, at(4));
        assert_eq!(t.next(Some(1), "start", at(5)), None);
        assert_eq!(t.next(Some(1), "off", at(6)).as_deref(), Some("off"));
        assert_eq!(t.next(Some(2), "start", at(100)), None);
        assert_eq!((t.crashes, t.next(Some(2), "start", at(103)).as_deref()), (0, Some("start")));
        t.done("start".into(), true, at(103));
        assert_eq!(t.next(Some(2), "start", at(111)), None);
        assert_eq!(t.next(Some(2), "start", at(112)).as_deref(), Some("start"));
        assert_eq!(t.next(Some(2), "start", at(113)), None);
        t.sent.clear();
        for _ in 0..5 {
            t.done("start".into(), false, at(114));
        }
        assert_eq!(t.next(Some(2), "start", at(115)), None);
    }
    #[test]
    fn quick_crashes_are_counted() {
        let start = Instant::now();
        let mut t = Target::default();
        for (pid, second) in [(1, 0), (2, 10), (3, 20)] {
            let at = start + Duration::from_secs(second);
            t.next(Some(pid), "taskbar", at);
            t.done("taskbar".into(), true, at + Duration::from_secs(3));
        }
        assert_eq!(t.crashes, 2);
    }
}
