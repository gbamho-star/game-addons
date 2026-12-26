//! Transparency of Windows Terminal and of the older console window. Terminal
//! has its own setting for it. Only those two values in its file are changed, so
//! comments and everything else stay, and the old values come back when turned off.
use super::*;
use windows_sys::Win32::System::Registry::*;

const VALUES: [&str; 2] = ["opacity", "useAcrylic"];

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Choice {
    /// off, clear or frosted
    pub style: String,
    pub tint: u8,
    /// What each settings file held before, as written there.
    before: std::collections::BTreeMap<PathBuf, [Option<String>; 2]>,
    /// Opacity of the older console, 0 to 255.
    console: Option<u32>,
}
impl Default for Choice {
    fn default() -> Self {
        Self { style: "off".into(), tint: 60, before: Default::default(), console: None }
    }
}

/// Skips spaces and comments.
fn blank(b: &[u8], mut i: usize) -> usize {
    loop {
        match b.get(i..) {
            Some([c, ..]) if c.is_ascii_whitespace() => i += 1,
            Some([0xef, 0xbb, 0xbf, ..]) => i += 3,
            Some([b'/', b'/', ..]) => while b.get(i).is_some_and(|c| *c != b'\n') { i += 1 },
            Some([b'/', b'*', rest @ ..]) => {
                i = rest.windows(2).position(|w| w == b"*/").map_or(b.len(), |n| i + n + 4)
            }
            _ => return i,
        }
    }
}
fn string(b: &[u8], start: usize) -> Option<usize> {
    let mut i = start + 1;
    loop {
        match b.get(i)? {
            b'\\' => i += 2,
            b'"' => return Some(i + 1),
            _ => i += 1,
        }
    }
}
/// The end of the value that starts here.
fn value(b: &[u8], start: usize) -> Option<usize> {
    match b.get(start)? {
        b'"' => string(b, start),
        b'{' => members(b, start).map(|m| m.1),
        b'[' => {
            let mut i = blank(b, start + 1);
            while *b.get(i)? != b']' {
                i = blank(b, value(b, i)?);
                if *b.get(i)? == b',' { i = blank(b, i + 1) } else if b[i] != b']' { return None }
            }
            Some(i + 1)
        }
        _ => {
            let n = b[start..].iter().take_while(|c| c.is_ascii_alphanumeric() || b"+-.".contains(c)).count();
            (n > 0).then_some(start + n)
        }
    }
}
struct Member {
    name: String,
    start: usize,
    value: std::ops::Range<usize>,
}
fn members(b: &[u8], start: usize) -> Option<(Vec<Member>, usize)> {
    if *b.get(start)? != b'{' {
        return None;
    }
    let mut out = vec![];
    let mut i = blank(b, start + 1);
    while *b.get(i)? != b'}' {
        if b[i] != b'"' {
            return None;
        }
        let end = string(b, i)?;
        let colon = blank(b, end);
        if *b.get(colon)? != b':' {
            return None;
        }
        let from = blank(b, colon + 1);
        let to = value(b, from)?;
        out.push(Member { name: String::from_utf8(b[i + 1..end - 1].to_vec()).ok()?, start: i, value: from..to });
        i = blank(b, to);
        if *b.get(i)? == b',' { i = blank(b, i + 1) } else if b[i] != b'}' { return None }
    }
    Some((out, i + 1))
}
fn find(text: &str, object: usize, name: &str) -> Option<Option<Member>> {
    Some(members(text.as_bytes(), object)?.0.into_iter().find(|m| m.name == name))
}
/// Sets one value of the object that starts at `object`, or removes it.
fn put(text: &str, object: usize, name: &str, new: Option<&str>) -> Option<String> {
    let b = text.as_bytes();
    let (list, _) = members(b, object)?;
    let mut out = text.to_owned();
    match (list.iter().position(|m| m.name == name), new) {
        (Some(i), Some(new)) => out.replace_range(list[i].value.clone(), new),
        (Some(i), None) => {
            // Takes one comma along: the one after it, or before it for the last one.
            let after = blank(b, list[i].value.end);
            if b.get(after) == Some(&b',') {
                // Only as much space as put() adds, the rest was the user's.
                let end = after + 1 + usize::from(b.get(after + 1) == Some(&b' '));
                out.replace_range(list[i].start..end, "");
            } else {
                let from = if i > 0 { list[i - 1].value.end } else { list[i].start };
                out.replace_range(from..list[i].value.end, "");
            }
        }
        (None, Some(new)) => {
            let comma = if list.is_empty() { "" } else { ", " };
            out.insert_str(object + 1, &format!("\"{name}\": {new}{comma}"));
        }
        (None, None) => {}
    }
    Some(out)
}
/// Finds profiles.defaults, or adds it.
fn defaults(text: &str) -> Option<(String, usize)> {
    let root = blank(text.as_bytes(), 0);
    let mut text = text.to_owned();
    if find(&text, root, "profiles")?.is_none() {
        text = put(&text, root, "profiles", Some("{}"))?;
    }
    let profiles = find(&text, root, "profiles")??.value.start;
    if find(&text, profiles, "defaults")?.is_none() {
        text = put(&text, profiles, "defaults", Some("{}"))?;
    }
    let at = find(&text, profiles, "defaults")??.value.start;
    members(text.as_bytes(), at)?;
    Some((text, at))
}
fn current(text: &str) -> Option<[Option<String>; 2]> {
    let (text, at) = defaults(text)?;
    let get = |name| find(&text, at, name).flatten().map(|m| text[m.value].to_owned());
    Some(VALUES.map(get))
}
fn change(text: &str, new: &[Option<String>; 2]) -> Option<String> {
    if &current(text)? == new {
        return Some(text.to_owned());
    }
    let (mut text, at) = defaults(text)?;
    for (name, new) in VALUES.iter().zip(new) {
        text = put(&text, at, name, new.as_deref())?;
    }
    // Never writes something that can't be read back.
    (current(&text)? == *new).then_some(text)
}

fn files() -> Vec<PathBuf> {
    let Some(local) = std::env::var_os("LOCALAPPDATA").map(PathBuf::from) else { return vec![] };
    [
        r"Packages\Microsoft.WindowsTerminal_8wekyb3d8bbwe\LocalState",
        r"Packages\Microsoft.WindowsTerminalPreview_8wekyb3d8bbwe\LocalState",
        r"Microsoft\Windows Terminal",
    ]
    .iter()
    .map(|p| local.join(p).join("settings.json"))
    .filter(|p| p.is_file())
    .collect()
}
fn store(path: &Path, text: &str) -> Result<()> {
    let tmp = path.with_extension("game-addons.tmp");
    fs::write(&tmp, text).map_err(err)?;
    fs::rename(&tmp, path).map_err(|e| {
        let _ = fs::remove_file(&tmp);
        err(e)
    })
}
fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}
fn console_alpha(key: &str) -> u32 {
    let (mut value, mut size) = (255u32, 4u32);
    let code = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER, wide(key).as_ptr(), wide("WindowAlpha").as_ptr(),
            RRF_RT_REG_DWORD, std::ptr::null_mut(), (&raw mut value).cast(), &mut size,
        )
    };
    if code == 0 { value } else { 255 }
}
fn set_console_alpha(key: &str, value: u32) -> Result<()> {
    let code = unsafe {
        RegSetKeyValueW(
            HKEY_CURRENT_USER, wide(key).as_ptr(), wide("WindowAlpha").as_ptr(),
            REG_DWORD, (&raw const value).cast(), 4,
        )
    };
    if code == 0 { Ok(()) } else { Err(format!("console {code}")) }
}

impl Choice {
    pub fn load() -> Self {
        read("terminal")
    }
    /// Changes Terminal and saves the choice. Open windows follow right away.
    pub fn apply(&mut self) -> Result<()> {
        let files = files();
        if files.is_empty() && self.style != "off" {
            self.style = "off".into();
            return Err("missing".into());
        }
        self.apply_to(&files, "Console")?;
        write("terminal", self)
    }
    fn apply_to(&mut self, files: &[PathBuf], console: &str) -> Result<()> {
        if self.style == "off" {
            for (path, old) in &self.before {
                // Terminal may be uninstalled by now.
                if let Ok(text) = fs::read_to_string(path) {
                    let new = change(&text, old).ok_or("format")?;
                    if new != text {
                        store(path, &new)?;
                    }
                }
            }
            self.before.clear();
            if let Some(old) = self.console.take() {
                set_console_alpha(console, old)?;
            }
            return Ok(());
        }
        let new = [Some(self.tint.to_string()), Some((self.style == "frosted").to_string())];
        for path in files {
            let text = fs::read_to_string(path).map_err(err)?;
            let old = current(&text).ok_or("format")?;
            let next = change(&text, &new).ok_or("format")?;
            if !self.before.contains_key(path) {
                self.before.insert(path.clone(), old);
                // Remembered on disk first, so the old values can't get lost.
                if !cfg!(test) {
                    write("terminal", self)?;
                }
            }
            if next != text {
                store(path, &next)?;
            }
        }
        if self.console.is_none() {
            self.console = Some(console_alpha(console));
        }
        set_console_alpha(console, u32::from(self.tint.min(100)) * 255 / 100)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const FILE: &str = r#"// my settings
{
    "copyOnSelect": false, /* "profiles": { */
    "profiles":
    {
        "defaults": {},
        "list": [ { "name": "A } \" {", "opacity": 90 }, ]
    },
    "schemes": []
}
"#;
    #[test]
    fn only_two_values_change_and_come_back() {
        let on = [Some("60".to_owned()), Some("true".to_owned())];
        let new = change(FILE, &on).unwrap();
        assert_eq!(new, FILE.replace("\"defaults\": {}", "\"defaults\": {\"useAcrylic\": true, \"opacity\": 60}"));
        assert_eq!(change(&new, &[None, None]).unwrap(), FILE);
        // Own values are kept and return as they were written.
        let own = FILE.replace("\"defaults\": {}", "\"defaults\": { \"font\": {\"size\": 11}, \"opacity\": 85 // mine\n }");
        let old = current(&own).unwrap();
        assert_eq!(old, [Some("85".into()), None]);
        assert_eq!(change(&change(&own, &on).unwrap(), &old).unwrap(), own);
    }
    #[test]
    fn missing_parts_are_added_and_unknown_formats_are_left_alone() {
        let on = [Some("5".to_owned()), Some("false".to_owned())];
        for text in ["{}", "{\"profiles\":{\"list\":[]}}", "\u{feff}{ \"a\": -1.5e3 }"] {
            let new = change(text, &on).unwrap();
            assert_eq!(current(&new).unwrap(), on);
            let strict: V = serde_json::from_str(new.trim_start_matches('\u{feff}')).unwrap();
            assert_eq!(strict["profiles"]["defaults"]["opacity"], 5);
        }
        for text in ["", "{", "[]", "{\"profiles\": []}", "{\"profiles\": {\"defaults\": 3}}", "{\"a\" 1}", "{\"a\": \"x"] {
            assert_eq!(change(text, &on), None, "{text}");
        }
    }
    #[test]
    fn turning_off_restores_the_file_and_the_console() {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("settings.json");
        fs::write(&path, FILE).unwrap();
        let key = format!(r"Software\QUANT-test-{}", uuid::Uuid::new_v4());
        set_console_alpha(&key, 240).unwrap();
        let mut choice = Choice { style: "frosted".into(), ..Default::default() };
        let run = || -> Result<()> {
            choice.apply_to(&[path.clone()], &key)?;
            choice.style = "clear".into();
            choice.tint = 20;
            choice.apply_to(&[path.clone()], &key)?;
            let now = current(&fs::read_to_string(&path).map_err(err)?).unwrap();
            assert_eq!(now, [Some("20".into()), Some("false".into())]);
            assert_eq!(console_alpha(&key), 51);
            choice.style = "off".into();
            choice.apply_to(&[path.clone()], &key)?;
            assert_eq!(fs::read_to_string(&path).map_err(err)?, FILE);
            assert_eq!(console_alpha(&key), 240);
            assert_eq!(fs::read_dir(root.path()).unwrap().count(), 1);
            Ok(())
        };
        let out = std::panic::catch_unwind(std::panic::AssertUnwindSafe(run));
        unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, wide(&key).as_ptr()) };
        out.unwrap().unwrap();
    }
}
