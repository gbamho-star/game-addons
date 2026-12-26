//! Reads QR codes from the screen, a picture or the clipboard. Everything stays on
//! the PC, and a link only opens when its button is pressed.
use super::*;
use layout::{MUTED, RED, action_cell, green, primary, tr};

type Found = std::result::Result<Vec<String>, String>;

#[derive(Default)]
pub struct Panel {
    codes: Vec<String>,
    note: String,
    failed: bool,
    job: Option<mpsc::Receiver<Found>>,
}

fn look(img: &image::GrayImage, inverted: bool, out: &mut Vec<String>) {
    let mut ready = rqrr::PreparedImage::prepare_from_greyscale(img.width() as _, img.height() as _, |x, y| {
        let v = img.get_pixel(x as _, y as _).0[0];
        if inverted { 255 - v } else { v }
    });
    for grid in ready.detect_grids() {
        if let Ok((_, text)) = grid.decode()
            && !text.is_empty()
            && !out.contains(&text)
        {
            out.push(text);
        }
    }
}
/// Every code in the picture. Small ones are enlarged and light-on-dark ones flipped.
pub fn decode(img: &image::RgbImage) -> Vec<String> {
    let grey = image::imageops::grayscale(img);
    let mut out = Vec::new();
    look(&grey, false, &mut out);
    look(&grey, true, &mut out);
    if out.is_empty() && grey.width().max(grey.height()) <= 2600 {
        let big = image::imageops::resize(&grey, grey.width() * 2, grey.height() * 2, image::imageops::Triangle);
        look(&big, false, &mut out);
        look(&big, true, &mut out);
    }
    out
}
/// Only web addresses can be opened, everything else is just text.
fn link(text: &str) -> Option<url::Url> {
    let url = url::Url::parse(text.trim()).ok()?;
    (matches!(url.scheme(), "http" | "https") && url.has_host()).then_some(url)
}
/// Name and password out of a Wi-Fi code.
fn wifi(text: &str) -> Option<(String, String)> {
    let rest = text.strip_prefix("WIFI:").or_else(|| text.strip_prefix("wifi:"))?;
    let (mut name, mut password) = (None, String::new());
    let (mut part, mut chars) = (String::new(), rest.chars());
    let mut take = |part: &mut String| {
        if let Some((key, value)) = part.split_once(':') {
            match key {
                "S" => name = Some(value.to_owned()),
                "P" => password = value.to_owned(),
                _ => {}
            }
        }
        part.clear();
    };
    while let Some(c) = chars.next() {
        match c {
            '\\' => part.extend(chars.next()),
            ';' => take(&mut part),
            c => part.push(c),
        }
    }
    take(&mut part);
    name.map(|n| (n, password))
}
pub fn open(address: &str) -> bool {
    use windows_sys::Win32::UI::Shell::ShellExecuteW;
    let wide = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<u16>>();
    let status = unsafe {
        ShellExecuteW(
            std::ptr::null_mut(),
            wide("open").as_ptr(),
            wide(address).as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            1,
        )
    };
    status as isize > 32
}
impl Panel {
    fn start(&mut self, ctx: &Context, work: impl FnOnce() -> Found + Send + 'static) {
        let (tx, rx) = mpsc::channel();
        let ctx = ctx.clone();
        self.codes.clear();
        self.note.clear();
        self.job = Some(rx);
        std::thread::spawn(move || {
            let _ = tx.send(work());
            ctx.request_repaint();
        });
    }
    fn finish(&mut self, en: bool, found: Found) {
        self.failed = !matches!(&found, Ok(v) if !v.is_empty());
        match found {
            Ok(codes) => {
                self.note = match codes.len() {
                    0 => tr(
                        en,
                        "Žádný QR kód. Zvětši ho, ať je celý vidět, a zkus to znovu.",
                        "No QR code found. Make it bigger so all of it shows, then try again.",
                    )
                    .into(),
                    1 => tr(en, "Nalezen 1 kód", "Found 1 code").into(),
                    n => format!("{} {n} {}", tr(en, "Nalezeno", "Found"), tr(en, "kódů", "codes")),
                };
                self.codes = codes;
            }
            Err(e) => self.note = e,
        }
    }
    pub fn ui(&mut self, ui: &mut Ui, en: bool, app: &AppHandle) {
        let t = |cs, e| tr(en, cs, e);
        let ctx = ui.ctx().clone();
        if let Some(rx) = &self.job {
            match rx.try_recv() {
                Ok(found) => {
                    self.job = None;
                    self.finish(en, found);
                }
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.job = None;
                    self.finish(en, Err(t("Skenování selhalo.", "The scan stopped early. Try again.").into()));
                }
                Err(_) => ctx.request_repaint_after(Duration::from_millis(100)),
            }
        }
        ui.add_enabled_ui(self.job.is_none(), |ui| {
            if primary(ui, t("Skenovat obrazovku", "Scan my screen")) && app.hwnd != 0 {
                let app = app.clone();
                self.start(&ctx, move || {
                    // The window would cover the code.
                    app.visible(false);
                    std::thread::sleep(Duration::from_millis(260));
                    let shots: Vec<_> = monitors().into_iter().map(|m| vision::grab(m, 4096)).collect();
                    app.visible(true);
                    let mut codes = Vec::new();
                    for shot in shots {
                        for code in decode(&shot?) {
                            if !codes.contains(&code) {
                                codes.push(code);
                            }
                        }
                    }
                    Ok(codes)
                });
            }
            let mut path = ui.input(|i| i.raw.dropped_files.iter().find_map(|f| f.path.clone()));
            if action_cell(ui, t("Vybrat obrázek", "Choose a picture"), false) {
                path = rfd::FileDialog::new()
                    .add_filter("Image", &["jpg", "jpeg", "png", "bmp", "webp", "gif"])
                    .pick_file();
            }
            if let Some(path) = path {
                self.start(&ctx, move || Ok(decode(&vision::load_file(&path)?)));
            }
            if action_cell(ui, t("Vložit ze schránky", "Paste a picture"), false) {
                match vision::from_clipboard() {
                    Some(img) => self.start(&ctx, move || Ok(decode(&img))),
                    None => self.finish(en, Err(t(
                        "Ve schránce není obrázek.",
                        "There's no picture in the clipboard. Copy one first.",
                    ).into())),
                }
            }
        });
        if self.job.is_some() {
            ui.spinner();
        }
        if !self.note.is_empty() {
            ui.colored_label(if self.failed { RED } else { green() }, &self.note);
        }
        for code in &self.codes {
            ui.separator();
            let copy = if let Some((name, password)) = wifi(code) {
                ui.label(format!("Wi-Fi: {name}"));
                ui.add(Label::new(format!("{}: {password}", t("Heslo", "Password"))).wrap().selectable(true));
                password
            } else {
                ui.add(Label::new(code).wrap().selectable(true));
                code.clone()
            };
            if let Some(url) = link(code) {
                // The real site first: long addresses can hide it.
                ui.colored_label(MUTED, format!("{} {}", t("Vede na", "Goes to"), url.host_str().unwrap_or_default()));
                if action_cell(ui, t("Otevřít odkaz", "Open link"), false) && !cfg!(test) {
                    open(url.as_str());
                }
            }
            if action_cell(ui, t("Kopírovat", "Copy"), false) {
                ctx.copy_text(copy);
            }
        }
        controls::hint(ui, t(
            "Game Addons se na chvíli skryje a přečte všechny kódy na obrazovce. Obrázek můžeš i přetáhnout sem. Nic neopustí počítač.",
            "Game Addons hides for a moment and reads every code on your screen. You can also drop a picture here. Nothing leaves your PC.",
        ));
    }
    #[cfg(test)]
    pub fn demo(&mut self) {
        self.finish(true, Ok(vec!["https://example.com/menu".into(), "WIFI:T:WPA;S:Home;P:cat;;".into()]));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn picture(text: &str, cell: u32, dark: [u8; 3], light: [u8; 3]) -> image::RgbImage {
        let code = qrcode::QrCode::new(text).unwrap();
        let n = code.width() as u32;
        image::RgbImage::from_fn((n + 8) * cell, (n + 8) * cell, |x, y| {
            let (x, y) = ((x / cell).wrapping_sub(4), (y / cell).wrapping_sub(4));
            let on = x < n && y < n && code[(x as usize, y as usize)] == qrcode::Color::Dark;
            image::Rgb(if on { dark } else { light })
        })
    }
    #[test]
    fn reads_codes_on_a_busy_screen() {
        let mut screen = image::RgbImage::from_fn(1920, 1080, |x, y| image::Rgb([(x / 9) as u8, (y / 7) as u8, 90]));
        for (i, img) in [
            picture("https://example.com/a", 5, [0; 3], [255; 3]),
            picture("žluťoučký kůň", 4, [230; 3], [20; 3]),
        ].iter().enumerate() {
            image::imageops::overlay(&mut screen, img, 200 + 800 * i as i64, 300);
        }
        let mut codes = decode(&screen);
        codes.sort();
        assert_eq!(codes, ["https://example.com/a", "žluťoučký kůň"]);
        assert_eq!(decode(&picture("tiny", 2, [0; 3], [255; 3])), ["tiny"]);
        assert!(decode(&image::RgbImage::new(300, 300)).is_empty());
    }
    #[test]
    fn only_web_links_open() {
        assert_eq!(link("https://example.com@evil.test/x").unwrap().host_str(), Some("evil.test"));
        for bad in ["file:///C:/Windows/notepad.exe", "ms-settings:display", "C:\\a.exe", "javascript:alert(1)", "hello"] {
            assert!(link(bad).is_none(), "{bad}");
        }
    }
    #[test]
    fn wifi_codes_are_unescaped() {
        assert_eq!(wifi(r"WIFI:T:WPA;S:My\;Net;P:a\:b\\c;;"), Some(("My;Net".into(), r"a:b\c".into())));
        assert_eq!(wifi("WIFI:S:Open;;"), Some(("Open".into(), String::new())));
        assert!(wifi("https://example.com").is_none());
    }
}
