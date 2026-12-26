//! Changes how the desktop Spotify looks. Its interface is a web page inside a zip
//! file. New files are only added after the original bytes, so cutting the file
//! back to its old length undoes everything. Songs, ads and accounts aren't touched.
use super::*;
use layout::{MUTED, RED, action_cell, choose, green, primary, tr};

const STYLE: &str = "game-addons.css";
const LETTERS: &str = "game-addons.ttf";
const MARK: &str = "/* game-addons ";
const DOWNLOAD: &str = "https://download.scdn.co/SpotifySetup.exe";
const PIXEL: &[u8] = include_bytes!("../ui/explorer/PixelifySans.ttf");

type Rgb = [u8; 3];

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Choice {
    pub theme: String,
    /// Window, panels, accent and text, used by the "own" theme.
    colours: [Rgb; 4],
    font: String,
    square: bool,
    css: String,
}
impl Default for Choice {
    fn default() -> Self {
        Self {
            theme: "midnight".into(),
            colours: [[10, 10, 14], [24, 24, 32], [255, 140, 60], [255, 255, 255]],
            font: "spotify".into(),
            square: false,
            css: String::new(),
        }
    }
}
fn preset(name: &str) -> Option<[Rgb; 4]> {
    let white = [255, 255, 255];
    Some(match name {
        "midnight" => [[4, 6, 14], [14, 18, 34], [122, 146, 255], white],
        "ocean" => [[3, 20, 28], [8, 36, 48], [64, 214, 230], [232, 250, 255]],
        "rose" => [[26, 8, 18], [44, 16, 31], [255, 122, 168], [255, 238, 244]],
        "forest" => [[8, 18, 12], [18, 34, 24], [158, 220, 92], [240, 250, 236]],
        "sunset" => [[26, 10, 8], [45, 20, 16], [255, 150, 70], [255, 242, 232]],
        _ => return None,
    })
}
fn mix(a: Rgb, b: Rgb, part: f32) -> Rgb {
    std::array::from_fn(|i| (a[i] as f32 + (b[i] as f32 - a[i] as f32) * part).round() as u8)
}
fn hex([r, g, b]: Rgb) -> String {
    format!("#{r:02x}{g:02x}{b:02x}")
}
/// Black or white, whichever reads better on the colour.
fn over([r, g, b]: Rgb) -> Rgb {
    let light = 0.299 * r as f32 + 0.587 * g as f32 + 0.114 * b as f32;
    if light > 140. { [0; 3] } else { [255; 3] }
}
fn surface(base: Rgb, text: Rgb) -> String {
    let c = |part| hex(mix(base, text, part));
    format!(
        "--background-base:{};--background-highlight:{};--background-press:{};--background-elevated-base:{};--background-elevated-highlight:{};--background-elevated-press:{};",
        c(0.), c(0.07), c(0.03), c(0.06), c(0.12), c(0.04)
    )
}
impl Choice {
    fn colours(&self) -> [Rgb; 4] {
        preset(&self.theme).unwrap_or(self.colours)
    }
    fn style(&self, original: usize) -> String {
        let mut css = format!("{MARK}{original} */\n");
        if self.theme != "spotify" {
            let [window, panel, accent, text] = self.colours();
            let (a, t) = (hex(accent), hex(text));
            let quiet = hex(mix(panel, text, 0.68));
            let on = over(accent);
            css += &format!(
                "html.encore-dark-theme,html.encore-dark-theme .encore-base-set{{{}--text-base:{t};--text-subdued:{quiet};--text-bright-accent:{a};--text-positive:{a};--essential-base:{t};--essential-subdued:{quiet};--essential-bright-accent:{a};--essential-positive:{a};--decorative-base:{t};--decorative-subdued:{}}}\n",
                surface(panel, text),
                hex(mix(panel, text, 0.14)),
            );
            css += &format!(
                "html.encore-dark-theme .encore-app-frame-set{{{}--text-base:{t};--text-subdued:{quiet}}}\n",
                surface(window, text)
            );
            css += &format!(
                "html.encore-dark-theme .encore-bright-accent-set{{--background-base:{a};--background-highlight:{};--background-press:{};--text-base:{};--essential-base:{}}}\nbody{{background:{}}}\n",
                hex(mix(accent, [255; 3], 0.15)),
                hex(mix(accent, [0; 3], 0.15)),
                hex(on),
                hex(on),
                hex(window),
            );
        }
        let family = match self.font.as_str() {
            "pixel" => "Game Addons Pixel",
            "segoe" => "Segoe UI",
            "comic" => "Comic Sans MS",
            "mono" => "Consolas",
            "serif" => "Georgia",
            _ => "",
        };
        if self.font == "pixel" {
            css += &format!("@font-face{{font-family:'{family}';src:url('/{LETTERS}')}}\n");
        }
        if !family.is_empty() {
            let stack = format!("'{family}',SpotifyMixUI,sans-serif");
            css += &format!("html:root{{--encore-body-font-stack:{stack};--encore-title-font-stack:{stack};--encore-variable-font-stack:{stack}}}\n");
        }
        if self.square {
            css += "*,*::before,*::after{border-radius:0!important}\n";
        }
        css + &self.css
    }
}

fn crc(data: &[u8]) -> u32 {
    let table: [u32; 256] = std::array::from_fn(|n| {
        (0..8).fold(n as u32, |c, _| if c & 1 == 1 { 0xedb8_8320 ^ (c >> 1) } else { c >> 1 })
    });
    !data.iter().fold(!0, |c, b| table[((c ^ *b as u32) & 0xff) as usize] ^ (c >> 8))
}
fn short(b: &[u8], i: usize) -> Option<usize> {
    Some(u16::from_le_bytes(b.get(i..i + 2)?.try_into().ok()?) as usize)
}
fn long(b: &[u8], i: usize) -> Option<usize> {
    Some(u32::from_le_bytes(b.get(i..i + 4)?.try_into().ok()?) as usize)
}
struct Entry {
    name: String,
    /// The whole record in the list at the end of the zip.
    record: std::ops::Range<usize>,
    method: usize,
    packed: usize,
    at: usize,
}
/// The list at the end of a zip file. Anything unusual is refused, not guessed.
fn entries(b: &[u8]) -> Option<Vec<Entry>> {
    let from = b.len().checked_sub(22)?;
    let end = (from.saturating_sub(65535)..=from).rev().find(|&i| b[i..].starts_with(b"PK\x05\x06"))?;
    let (count, mut i) = (short(b, end + 10)?, long(b, end + 16)?);
    if count == 0xffff || short(b, end + 8)? != count {
        return None;
    }
    let mut list = Vec::new();
    for _ in 0..count {
        if !b.get(i..)?.starts_with(b"PK\x01\x02") {
            return None;
        }
        let name = short(b, i + 28)?;
        let next = i + 46 + name + short(b, i + 30)? + short(b, i + 32)?;
        list.push(Entry {
            name: String::from_utf8(b.get(i + 46..i + 46 + name)?.to_vec()).ok()?,
            record: i..next,
            method: short(b, i + 10)?,
            packed: long(b, i + 20)?,
            at: long(b, i + 42)?,
        });
        i = next;
    }
    (i == end).then_some(list)
}
fn content(b: &[u8], e: &Entry) -> Option<Vec<u8>> {
    if !b.get(e.at..)?.starts_with(b"PK\x03\x04") {
        return None;
    }
    let start = e.at + 30 + short(b, e.at + 26)? + short(b, e.at + 28)?;
    let raw = b.get(start..start.checked_add(e.packed)?)?;
    match e.method {
        0 => Some(raw.to_vec()),
        8 => miniz_oxide::inflate::decompress_to_vec_with_limit(raw, 16 << 20).ok(),
        _ => None,
    }
}
/// Length of the untouched file inside a changed one.
fn original(b: &[u8]) -> Option<usize> {
    let list = entries(b)?;
    let css = content(b, list.iter().find(|e| e.name == STYLE)?)?;
    let n = std::str::from_utf8(&css).ok()?.strip_prefix(MARK)?.split(' ').next()?.parse().ok()?;
    (n < b.len() && entries(&b[..n]).is_some()).then_some(n)
}
fn restyle(b: &[u8], choice: &Choice) -> Option<Vec<u8>> {
    let clean = &b[..original(b).unwrap_or(b.len())];
    let list = entries(clean)?;
    let page = list.iter().find(|e| e.name == "index.html")?;
    let html = String::from_utf8(content(clean, page)?).ok()?;
    let at = html.find("</head>")?;
    let html = format!("{}<link href=\"/{STYLE}\" rel=\"stylesheet\">{}", &html[..at], &html[at..]);
    let mut add = vec![("index.html", html.into_bytes()), (STYLE, choice.style(clean.len()).into_bytes())];
    if choice.font == "pixel" {
        add.push((LETTERS, PIXEL.to_vec()));
    }
    let mut out = clean.to_vec();
    let mut index = Vec::new();
    for e in list.iter().filter(|e| add.iter().all(|a| a.0 != e.name)) {
        index.extend_from_slice(&clean[e.record.clone()]);
    }
    let count = list.len() + add.len() - 1;
    for (name, data) in &add {
        let at = out.len() as u32;
        let mut head = Vec::new();
        // Version, flags, method "stored", then 1 January 1980 as the time.
        for v in [20u16, 0, 0, 0, 0x21] {
            head.extend(v.to_le_bytes());
        }
        for v in [crc(data), data.len() as u32, data.len() as u32, name.len() as u32] {
            head.extend(v.to_le_bytes());
        }
        out.extend(b"PK\x03\x04");
        out.extend(&head);
        out.extend(name.as_bytes());
        out.extend(data);
        index.extend(b"PK\x01\x02\x14\x00");
        index.extend(&head);
        index.extend([0; 10]);
        index.extend(at.to_le_bytes());
        index.extend(name.as_bytes());
    }
    let (at, size) = (out.len() as u32, index.len() as u32);
    out.extend(index);
    out.extend(b"PK\x05\x06\0\0\0\0");
    for _ in 0..2 {
        out.extend(u16::try_from(count).ok()?.to_le_bytes());
    }
    out.extend(size.to_le_bytes());
    out.extend(at.to_le_bytes());
    out.extend([0, 0]);
    // Read it back before it goes anywhere near Spotify.
    (original(&out) == Some(clean.len()) && entries(&out)?.len() == count).then_some(out)
}
/// Writes next to the file first, so a full disk can't leave half of it.
fn replace(path: &Path, data: &[u8]) -> Result<()> {
    let temp = path.with_extension("game-addons");
    fs::write(&temp, data).and_then(|_| fs::rename(&temp, path)).map_err(|e| {
        let _ = fs::remove_file(&temp);
        err(e)
    })
}
fn apply(path: &Path, choice: Option<&Choice>) -> Result<()> {
    let b = fs::read(path).map_err(err)?;
    match choice {
        Some(c) => replace(path, &restyle(&b, c).ok_or("format")?),
        None => match original(&b) {
            Some(n) => replace(path, &b[..n]),
            None => Ok(()),
        },
    }
}

fn home() -> PathBuf {
    PathBuf::from(std::env::var_os("APPDATA").unwrap_or_default()).join("Spotify")
}
fn page() -> PathBuf {
    home().join("Apps").join("xpui.spa")
}
fn store() -> bool {
    PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap_or_default())
        .join("Packages/SpotifyAB.SpotifyMusic_zpdnekdrzrea0")
        .is_dir()
}
fn system(tool: &str) -> std::process::Command {
    let root = std::env::var_os("SystemRoot").unwrap_or("C:\\Windows".into());
    engine::hidden(std::process::Command::new(PathBuf::from(root).join("System32").join(tool)))
}
fn running() -> bool {
    system("tasklist.exe")
        .args(["/FI", "IMAGENAME eq Spotify.exe", "/NH", "/FO", "CSV"])
        .output()
        .is_ok_and(|o| String::from_utf8_lossy(&o.stdout).contains("Spotify.exe"))
}
/// Closes Spotify, changes the file and opens Spotify again.
fn change(choice: Option<Choice>) -> Result<()> {
    if running() {
        let _ = system("taskkill.exe").args(["/F", "/IM", "Spotify.exe"]).output();
        for _ in 0..30 {
            if !running() {
                break;
            }
            std::thread::sleep(Duration::from_millis(150));
        }
    }
    let result = apply(&page(), choice.as_ref());
    let _ = std::process::Command::new(home().join("Spotify.exe")).current_dir(home()).spawn();
    result
}

#[derive(Default)]
pub struct Panel {
    loaded: Option<Instant>,
    choice: Choice,
    found: bool,
    store: bool,
    on: bool,
    note: String,
    failed: bool,
    job: Option<mpsc::Receiver<(bool, Result<()>)>>,
}
impl Panel {
    fn refresh(&mut self) {
        if self.loaded.is_none() {
            self.choice = read("spotify");
        }
        self.loaded = Some(Instant::now());
        self.found = page().is_file();
        self.store = store();
        self.on = self.found && fs::read(page()).is_ok_and(|b| original(&b).is_some());
    }
    fn start(&mut self, ctx: &Context, choice: Option<Choice>) {
        let (tx, rx) = mpsc::channel();
        let ctx = ctx.clone();
        self.note.clear();
        self.job = Some(rx);
        std::thread::spawn(move || {
            let on = choice.is_some();
            let _ = tx.send((on, change(choice)));
            ctx.request_repaint();
        });
    }
    pub fn ui(&mut self, ui: &mut Ui, en: bool) {
        let t = |cs, e| tr(en, cs, e);
        let ctx = ui.ctx().clone();
        // Looks again now and then, so a fresh install shows up by itself.
        let old = if self.found { 600 } else { 3 };
        if !cfg!(test) && self.job.is_none() && self.loaded.is_none_or(|at| at.elapsed().as_secs() >= old) {
            self.refresh();
        }
        if let Some(rx) = &self.job {
            match rx.try_recv() {
                Ok((on, result)) => {
                    self.job = None;
                    self.failed = result.is_err();
                    self.note = match result {
                        Ok(()) if on => t("Hotovo. Spotify se otevírá znovu.", "Done. Spotify is opening again."),
                        Ok(()) => t("Spotify vypadá zase jako dřív.", "Spotify looks normal again."),
                        Err(e) if e == "format" => t(
                            "Tahle verze Spotify má jiný soubor, proto se nic nezměnilo.",
                            "This Spotify version stores its look differently, so nothing was changed.",
                        ),
                        Err(_) => t(
                            "Soubor Spotify nejde změnit. Zavři Spotify a zkus to znovu.",
                            "Couldn't change Spotify's file. Close Spotify and try again.",
                        ),
                    }
                    .into();
                    self.refresh();
                }
                Err(mpsc::TryRecvError::Disconnected) => self.job = None,
                Err(_) => ctx.request_repaint_after(Duration::from_millis(100)),
            }
        }
        if !self.found {
            ctx.request_repaint_after(Duration::from_secs(3));
            ui.label(if self.store {
                t(
                    "Máš Spotify z Microsoft Store. Windows jeho soubory zamyká, takže vzhled změnit nejde. Funguje běžná verze od Spotify.",
                    "You have the Microsoft Store Spotify. Windows locks its files, so its look can't be changed. The normal version from Spotify works.",
                )
            } else {
                t("Spotify tu není. Nejdřív ho nainstaluj.", "Spotify isn't installed yet. Install it first.")
            });
            if primary(ui, t("Stáhnout Spotify", "Download Spotify")) && !cfg!(test) {
                scanner::open(DOWNLOAD);
            }
            controls::hint(ui, t(
                "Otevře oficiální instalátor v prohlížeči. Verzi ze Store nejdřív odinstaluj. Playlisty zůstanou na tvém účtu.",
                "Opens Spotify's own installer in your browser. Uninstall the Store version first. Your playlists stay on your account.",
            ));
            return;
        }
        let idle = self.job.is_none();
        ui.add_enabled_ui(idle, |ui| {
            let c = &mut self.choice;
            choose(ui, "spotify-theme", t("Motiv", "Theme"), &mut c.theme, &[
                ("spotify".into(), t("Původní barvy", "Spotify's own colours").into()),
                ("midnight".into(), t("Půlnoc", "Midnight").into()),
                ("ocean".into(), t("Oceán", "Ocean").into()),
                ("rose".into(), t("Růže", "Rose").into()),
                ("forest".into(), t("Les", "Forest").into()),
                ("sunset".into(), t("Západ slunce", "Sunset").into()),
                ("own".into(), t("Vlastní barvy", "My own colours").into()),
            ]);
            if c.theme != "spotify" {
                let own = c.theme == "own";
                let mut shown = c.colours();
                let names = [t("Okno", "Window"), t("Panely", "Panels"), t("Tlačítka", "Buttons"), t("Text", "Text")];
                ui.add_enabled_ui(own, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        for (colour, name) in shown.iter_mut().zip(names) {
                            ui.color_edit_button_srgb(colour);
                            ui.label(name);
                            ui.add_space(6.);
                        }
                    });
                });
                if own {
                    c.colours = shown;
                }
            }
            choose(ui, "spotify-font", t("Písmo", "Font"), &mut c.font, &[
                ("spotify".into(), t("Původní písmo", "Spotify's own font").into()),
                ("pixel".into(), "Pixelify Sans".into()),
                ("segoe".into(), "Segoe UI".into()),
                ("comic".into(), "Comic Sans".into()),
                ("mono".into(), "Consolas".into()),
                ("serif".into(), "Georgia".into()),
            ]);
            controls::switch(ui, &mut c.square, t("Hranaté rohy", "Square corners"));
            ui.collapsing(t("Vlastní CSS", "Your own CSS"), |ui| {
                ui.add(TextEdit::multiline(&mut c.css).code_editor().desired_rows(4).char_limit(100_000).desired_width(f32::INFINITY));
                ui.colored_label(MUTED, t("Kopíruj jen CSS, kterému věříš.", "Only paste CSS you trust."));
            });
        });
        ui.add_enabled_ui(idle, |ui| {
            if primary(ui, t("Použít a restartovat Spotify", "Apply and restart Spotify")) && !cfg!(test) {
                let _ = write("spotify", &self.choice);
                self.start(&ctx, Some(self.choice.clone()));
            }
            if self.on && action_cell(ui, t("Vrátit původní vzhled", "Back to normal"), false) && !cfg!(test) {
                self.start(&ctx, None);
            }
        });
        if !idle {
            ui.spinner();
        }
        if !self.note.is_empty() {
            ui.colored_label(if self.failed { RED } else { green() }, &self.note);
        }
        controls::hint(ui, t(
            "Hudba se na chvíli zastaví. Aktualizace Spotify vzhled vrátí, pak ho stačí použít znovu.",
            "Music stops for a moment. When Spotify updates itself the look goes back to normal, so just apply it again.",
        ));
    }
    #[cfg(test)]
    pub fn demo(&mut self) {
        self.found = true;
        self.on = true;
        self.choice.theme = "own".into();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    /// A small zip with a packed page and one other file, like Spotify's.
    fn sample() -> Vec<u8> {
        let page = b"<html><head><title>x</title></head><body></body></html>";
        let packed = miniz_oxide::deflate::compress_to_vec(page, 6);
        let (mut out, mut index) = (Vec::new(), Vec::new());
        for (name, method, data, full) in [("index.html", 8u16, &packed[..], &page[..]), ("a.js", 0, b"let a", b"let a")] {
            let at = out.len() as u32;
            let mut head = Vec::new();
            for v in [20, 0, method, 0, 0x21] {
                head.extend(v.to_le_bytes());
            }
            for v in [crc(full), data.len() as u32, full.len() as u32, name.len() as u32] {
                head.extend(v.to_le_bytes());
            }
            out.extend(b"PK\x03\x04");
            out.extend(&head);
            out.extend(name.as_bytes());
            out.extend(data);
            index.extend(b"PK\x01\x02\x14\x00");
            index.extend(&head);
            index.extend([0; 10]);
            index.extend(at.to_le_bytes());
            index.extend(name.as_bytes());
        }
        let (at, size) = (out.len() as u32, index.len() as u32);
        out.extend(index);
        out.extend(b"PK\x05\x06\0\0\0\0\x02\0\x02\0");
        out.extend(size.to_le_bytes());
        out.extend(at.to_le_bytes());
        out.extend([0, 0]);
        out
    }
    fn text(b: &[u8], name: &str) -> String {
        let list = entries(b).unwrap();
        String::from_utf8(content(b, list.iter().find(|e| e.name == name).unwrap()).unwrap()).unwrap()
    }
    #[test]
    fn changes_add_up_and_undo_exactly() {
        assert_eq!(crc(b"123456789"), 0xcbf4_3926);
        let clean = sample();
        assert!(original(&clean).is_none());
        let mut c = Choice { font: "pixel".into(), css: "p{color:red}".into(), ..Default::default() };
        let one = restyle(&clean, &c).unwrap();
        assert_eq!(entries(&one).unwrap().len(), 4);
        assert!(text(&one, "index.html").contains("game-addons.css\" rel=\"stylesheet\"></head>"));
        assert!(text(&one, STYLE).ends_with("p{color:red}"));
        assert_eq!(text(&one, "a.js"), "let a");
        // A second change starts from the original, not from the first one.
        c.font = "spotify".into();
        c.theme = "rose".into();
        let two = restyle(&one, &c).unwrap();
        assert_eq!(entries(&two).unwrap().len(), 3);
        assert_eq!(text(&two, "index.html").matches("game-addons").count(), 1);
        assert_eq!(&two[..original(&two).unwrap()], clean);

        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("xpui.spa");
        fs::write(&file, &clean).unwrap();
        apply(&file, Some(&c)).unwrap();
        assert_eq!(fs::read(&file).unwrap(), two);
        apply(&file, None).unwrap();
        assert_eq!(fs::read(&file).unwrap(), clean);
        apply(&file, None).unwrap();
        assert_eq!(fs::read(&file).unwrap(), clean);
        assert_eq!(fs::read_dir(folder.path()).unwrap().count(), 1);
    }
    #[test]
    fn unknown_files_stay_as_they_are() {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("xpui.spa");
        let half = sample()[..90].to_vec();
        for bad in [b"not a zip".to_vec(), vec![], half] {
            fs::write(&file, &bad).unwrap();
            assert_eq!(apply(&file, Some(&Choice::default())).unwrap_err(), "format");
            assert_eq!(fs::read(&file).unwrap(), bad);
        }
    }
    #[test]
    fn text_on_buttons_stays_readable() {
        assert_eq!(over([255, 230, 80]), [0; 3]);
        assert_eq!(over([20, 30, 120]), [255; 3]);
        let plain = Choice { theme: "spotify".into(), ..Default::default() }.style(7);
        assert_eq!(plain, "/* game-addons 7 */\n");
    }
    /// Checks a copy of the real file: set QUANT_TEST_SPA to it, the result goes next to it.
    #[test]
    #[ignore]
    fn real_file() {
        let path = PathBuf::from(std::env::var_os("QUANT_TEST_SPA").unwrap());
        let clean = fs::read(&path).unwrap();
        let c = Choice { theme: "rose".into(), font: "pixel".into(), ..Default::default() };
        let out = restyle(&clean, &c).unwrap();
        assert_eq!(&out[..original(&out).unwrap()], clean);
        fs::write(path.with_extension("changed.zip"), out).unwrap();
    }
}
