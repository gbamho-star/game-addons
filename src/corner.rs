//! The animated picture in the top left corner: the kung fu cat, one of the
//! characters in ui/corner.png (drawn by ui/corner.py) or the user's own GIFs.
use super::{*, layout::{MUTED, RED, primary, tr}};
use image::{AnimationDecoder, ImageDecoder, imageops::FilterType};

const DEFAULT: &str = "kungfu";
const PETS: [(&str, &str, &str); 12] = [
    ("orange", "Mává", "Waving cat"),
    ("night", "Noční kočka", "Night cat"),
    ("music", "Hudba", "Music cat"),
    ("sleepy", "Spí", "Sleepy cat"),
    ("gamer", "Hráč", "Gamer cat"),
    ("cool", "Frajer", "Cool cat"),
    ("ninja", "Ninja", "Ninja cat"),
    ("space", "Vesmír", "Space cat"),
    ("party", "Oslava", "Party cat"),
    ("shiba", "Shiba", "Shiba"),
    ("frog", "Žába", "Frog"),
    ("capy", "Kapybara", "Capybara"),
];
/// Own pictures are shrunk to this, so even a huge GIF stays light.
const SIDE: u32 = 112;
const FRAMES: usize = 150;
const COLUMNS: usize = 15;
const OWN: usize = 24;
const LIMIT: u64 = 100 << 20;
const TYPES: [&str; 6] = ["gif", "png", "jpg", "jpeg", "webp", "bmp"];

/// Frames of one picture laid out in rows, ready for the graphics card.
struct Strip {
    image: ColorImage,
    /// When each frame ends, in seconds.
    ends: Vec<f32>,
}
struct Sheet {
    texture: TextureHandle,
    ends: Vec<f32>,
}
fn frame_at(ends: &[f32], time: f64) -> usize {
    let total = f64::from(*ends.last().unwrap_or(&0.));
    if ends.len() < 2 || total <= 0. {
        return 0;
    }
    let now = time.rem_euclid(total) as f32;
    ends.partition_point(|end| *end <= now).min(ends.len() - 1)
}
fn shrink(frame: &image::RgbaImage) -> image::RgbaImage {
    let side = frame.width().min(frame.height()).max(1);
    let (x, y) = ((frame.width() - side.min(frame.width())) / 2, (frame.height() - side.min(frame.height())) / 2);
    let square = image::imageops::crop_imm(frame, x, y, side, side).to_image();
    image::imageops::resize(&square, SIDE, SIDE, FilterType::Triangle)
}
fn decode(path: &Path) -> Result<Strip> {
    if fs::metadata(path).map_err(err)?.len() > LIMIT {
        return Err("gif-large".into());
    }
    let bytes = fs::read(path).map_err(err)?;
    let mut frames: Vec<(image::RgbaImage, f32)> = vec![];
    if bytes.starts_with(b"GIF8") {
        let decoder = image::codecs::gif::GifDecoder::new(std::io::Cursor::new(&bytes)).map_err(err)?;
        let (w, h) = decoder.dimensions();
        if w > 4096 || h > 4096 {
            return Err("gif-large".into());
        }
        // A damaged end still leaves the frames before it.
        for frame in decoder.into_frames().map_while(std::result::Result::ok).take(1500) {
            let (n, d) = frame.delay().numer_denom_ms();
            let ms = n as f32 / d.max(1) as f32;
            // Browsers slow down GIFs without a usable delay the same way.
            let seconds = if ms < 20. { 0.1 } else { ms / 1000. };
            frames.push((shrink(frame.buffer()), seconds));
        }
    } else {
        let mut reader = image::ImageReader::new(std::io::Cursor::new(&bytes)).with_guessed_format().map_err(err)?;
        let mut limits = image::Limits::default();
        limits.max_image_width = Some(16384);
        limits.max_image_height = Some(16384);
        reader.limits(limits);
        frames.push((shrink(&reader.decode().map_err(err)?.into_rgba8()), 1.));
    }
    if frames.is_empty() {
        return Err("picture".into());
    }
    let step = frames.len().div_ceil(FRAMES);
    let kept = frames.len().div_ceil(step);
    let rows = kept.div_ceil(COLUMNS);
    let side = SIDE as usize;
    let mut sheet = image::RgbaImage::new((COLUMNS * side) as u32, (rows * side) as u32);
    let (mut ends, mut time) = (vec![], 0.);
    for (i, group) in frames.chunks(step).enumerate() {
        time += group.iter().map(|f| f.1).sum::<f32>();
        ends.push(time);
        image::imageops::replace(&mut sheet, &group[0].0, (i % COLUMNS * side) as i64, (i / COLUMNS * side) as i64);
    }
    Ok(Strip {
        image: ColorImage::from_rgba_unmultiplied([sheet.width() as _, sheet.height() as _], &sheet),
        ends,
    })
}
fn own_files(folder: &Path) -> Vec<String> {
    let mut out = fs::read_dir(folder)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| {
            let ext = Path::new(n).extension().map(|e| e.to_string_lossy().to_lowercase());
            ext.is_some_and(|e| TYPES.contains(&e.as_str()))
        })
        .collect::<Vec<_>>();
    out.sort_by_key(|n| n.to_lowercase());
    out.truncate(OWN);
    out
}
/// Checks that the picture can be shown and copies it to the app's folder.
fn import(path: &Path, folder: &Path) -> Result<String> {
    if own_files(folder).len() >= OWN {
        return Err("full".into());
    }
    decode(path)?;
    fs::create_dir_all(folder).map_err(err)?;
    let stem = path.file_stem().unwrap_or_default().to_string_lossy().chars().take(60).collect::<String>();
    let ext = path.extension().unwrap_or_default().to_string_lossy().to_lowercase();
    if !TYPES.contains(&ext.as_str()) {
        return Err("picture".into());
    }
    let name = (1..)
        .map(|n| if n == 1 { format!("{stem}.{ext}") } else { format!("{stem} {n}.{ext}") })
        .find(|n| !folder.join(n).exists())
        .ok_or("name")?;
    fs::copy(path, folder.join(&name)).map_err(err)?;
    Ok(name)
}

enum Done {
    Loaded(String, Result<Strip>),
    Added(Vec<Result<String>>),
}
#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Saved {
    picture: String,
}
#[derive(Default)]
pub struct Panel {
    ready: bool,
    choice: String,
    pets: Option<TextureHandle>,
    own: Vec<String>,
    sheets: HashMap<String, Option<Sheet>>,
    loading: Option<mpsc::Receiver<Done>>,
    adding: Option<mpsc::Receiver<Done>>,
    link: String,
    note: String,
    failed: bool,
}
impl Panel {
    fn folder() -> PathBuf {
        dir().join("Corner")
    }
    fn background(ctx: &Context, job: impl FnOnce() -> Done + Send + 'static) -> mpsc::Receiver<Done> {
        let (tx, rx) = mpsc::channel();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let _ = tx.send(job());
            ctx.request_repaint();
        });
        rx
    }
    /// Called every frame. Only the picture in use is read until the tool opens.
    pub fn poll(&mut self, ctx: &Context, all: bool) {
        if !self.ready {
            self.ready = true;
            self.choice = DEFAULT.into();
            let pets = image::load_from_memory(include_bytes!("../ui/corner.png")).unwrap().into_rgba8();
            self.pets = Some(ctx.load_texture(
                "corner",
                ColorImage::from_rgba_unmultiplied([pets.width() as _, pets.height() as _], &pets),
                TextureOptions::NEAREST,
            ));
            if !cfg!(test) {
                self.own = own_files(&Self::folder());
                let saved = read::<Saved>("corner").picture;
                if PETS.iter().any(|p| p.0 == saved) || self.own.contains(&saved) {
                    self.choice = saved;
                }
            }
        }
        if let Some(Done::Loaded(name, strip)) = self.loading.as_ref().and_then(|rx| rx.try_recv().ok()) {
            self.loading = None;
            let sheet = strip.ok().map(|s| Sheet {
                texture: ctx.load_texture(format!("corner {name}"), s.image, Default::default()),
                ends: s.ends,
            });
            self.sheets.insert(name, sheet);
        }
        if self.loading.is_none() {
            let next = self
                .own
                .iter()
                .find(|n| (all || **n == self.choice) && !self.sheets.contains_key(*n))
                .cloned();
            if let Some(name) = next {
                let path = Self::folder().join(&name);
                self.loading = Some(Self::background(ctx, move || Done::Loaded(name, decode(&path))));
            }
        }
    }
    fn select(&mut self, name: &str) {
        self.choice = name.into();
        if !cfg!(test) && write("corner", &Saved { picture: name.into() }).is_err() {
            self.failed = true;
            self.note = "corner.json".into();
        }
    }
    /// Texture, part of it to show and seconds until the next frame.
    fn part(&self, name: &str, time: f64, brand: Option<&TextureHandle>) -> Option<(TextureId, Rect, f64)> {
        let cut = |texture: &TextureHandle, frame: usize, columns: usize, rows: usize| {
            let cell = vec2(1. / columns as f32, 1. / rows as f32);
            let uv = pos2((frame % columns) as f32 * cell.x, (frame / columns) as f32 * cell.y);
            // Stay half a pixel inside the frame. Otherwise its neighbours bleed in.
            (texture.id(), Rect::from_min_size(uv, cell).shrink2(vec2(0.5, 0.5) / texture.size_vec2()))
        };
        if let Some(row) = PETS.iter().position(|p| p.0 == name) {
            let (id, uv) = cut(self.pets.as_ref()?, row * 12 + (time * 8.) as usize % 12, 12, PETS.len());
            return Some((id, uv, 1. / 8.));
        }
        if let Some(Some(sheet)) = self.sheets.get(name) {
            let rows = sheet.texture.size()[1] / SIDE as usize;
            let (id, uv) = cut(&sheet.texture, frame_at(&sheet.ends, time), COLUMNS, rows);
            return Some((id, uv, if sheet.ends.len() > 1 { 1. / 20. } else { 3600. }));
        }
        // ui/cat.jpg holds the whole animation in rows of 11 frames.
        let (id, uv) = cut(brand?, (time * 15.) as usize % 110, 11, 10);
        Some((id, uv, 1. / 15.))
    }
    fn paint(&self, ctx: &Context, p: &Painter, rect: Rect, round: u8, name: &str, brand: Option<&TextureHandle>) {
        // Rests while another window is active, so it never costs a game any frames.
        let id = Id::new("corner-time");
        let moving = ctx.style().animation_time > 0. && ctx.input(|i| i.viewport().focused == Some(true));
        let time = if moving {
            let now = ctx.input(|i| i.time);
            ctx.data_mut(|d| d.insert_temp(id, now));
            now
        } else {
            ctx.data(|d| d.get_temp::<f64>(id)).unwrap_or(0.)
        };
        let Some((texture, uv, next)) = self.part(name, time, brand) else { return };
        if moving {
            ctx.request_repaint_after(Duration::from_secs_f64(next));
        }
        p.add(eframe::egui::epaint::RectShape::filled(rect, round, Color32::WHITE).with_texture(texture, uv));
    }
    pub fn draw(&self, ctx: &Context, p: &Painter, rect: Rect, round: u8, brand: Option<&TextureHandle>) {
        self.paint(ctx, p, rect, round, &self.choice, brand);
    }
    fn add(&mut self, ctx: &Context, files: Vec<PathBuf>) {
        self.note.clear();
        self.adding = Some(Self::background(ctx, move || {
            Done::Added(files.iter().map(|f| import(f, &Self::folder())).collect())
        }));
    }
    fn add_link(&mut self, ctx: &Context) {
        self.note.clear();
        let source = self.link.trim().to_owned();
        self.adding = Some(Self::background(ctx, move || {
            let get = || {
                let tmp = tempfile::tempdir().map_err(err)?;
                let job = engine::Job { kind: "giflink".into(), source, option: String::new() };
                let file = engine::process(job, tmp.path(), &AtomicBool::new(false))?;
                import(&file, &Self::folder())
            };
            Done::Added(vec![get()])
        }));
    }
    pub fn ui(&mut self, ui: &mut Ui, en: bool, brand: Option<&TextureHandle>) {
        let t = |cs, e| tr(en, cs, e);
        self.poll(ui.ctx(), true);
        if let Some(Done::Added(list)) = self.adding.as_ref().and_then(|rx| rx.try_recv().ok()) {
            self.adding = None;
            self.own = own_files(&Self::folder());
            let bad = list.iter().find_map(|r| r.as_ref().err()).cloned();
            if let Some(name) = list.into_iter().flatten().last() {
                self.select(&name);
                self.link.clear();
            }
            self.failed = bad.is_some();
            self.note = match bad.as_deref() {
                None => t("Přidáno. Najdeš ho v rohu.", "Added. It's in the corner now.").into(),
                Some("full") => t("Vlastních obrázků může být 24. Nejdřív nějaký odeber.", "You can keep 24 of your own. Remove one first.").into(),
                Some(code @ ("gif-missing" | "gif-large" | "gif-failed")) => record::message(en, code),
                Some(_) => t("Tenhle obrázek nejde otevřít. Zkus GIF, PNG, JPG nebo WebP.", "Couldn't open that picture. Try a GIF, PNG, JPG or WebP.").into(),
            };
        }
        let idle = self.adding.is_none();
        let dropped = ui.input(|i| i.raw.dropped_files.iter().filter_map(|f| f.path.clone()).collect::<Vec<_>>());
        if idle && !dropped.is_empty() {
            self.add(ui.ctx(), dropped);
        }
        let mut names = vec![(DEFAULT.to_owned(), t("Kung-fu kočka", "Kung fu cat").to_owned())];
        names.extend(PETS.iter().map(|(id, cs, e)| ((*id).to_owned(), tr(en, cs, e).to_owned())));
        names.extend(self.own.iter().map(|n| {
            let stem = Path::new(n).file_stem().unwrap_or_default().to_string_lossy().into_owned();
            (n.clone(), stem)
        }));
        let small = controls::compact(ui);
        let gap = if small { 6. } else { 10. };
        let width = ui.available_width();
        let columns = ((width + gap) / (if small { 74. } else { 106. })).floor().max(2.);
        let side = ((width + gap) / columns - gap).floor();
        let caption = 20.;
        for row in names.chunks(columns as usize) {
            let area = ui.allocate_space(vec2(width, side + caption + gap)).1;
            for (i, (name, label)) in row.iter().enumerate() {
                let rect = Rect::from_min_size(area.min + vec2(i as f32 * (side + gap), 0.), Vec2::splat(side));
                let res = ui
                    .interact(rect, ui.id().with(("corner", name)), Sense::click())
                    .on_hover_cursor(CursorIcon::PointingHand);
                let active = self.choice == *name;
                res.widget_info(|| WidgetInfo::selected(WidgetType::RadioButton, true, active, label));
                ui.painter().rect_filled(rect, 8, layout::FIELD);
                if self.own.contains(name) && !matches!(self.sheets.get(name), Some(Some(_))) {
                    let sign = if self.sheets.contains_key(name) { "!" } else { "…" };
                    ui.painter().text(rect.center(), Align2::CENTER_CENTER, sign, controls::font(16., true), MUTED);
                } else {
                    self.paint(ui.ctx(), ui.painter(), rect, 8, name, brand);
                }
                if active || res.hovered() || res.has_focus() {
                    let color = if active { layout::green() } else { MUTED };
                    ui.painter().rect_stroke(rect, 8, Stroke::new(if active { 3. } else { 1.5_f32 }, color), StrokeKind::Outside);
                }
                let short = Label::new(RichText::new(label).font(controls::font(12., active))).truncate().selectable(false);
                let under = Rect::from_min_size(rect.left_bottom() + vec2(0., 3.), vec2(side, caption - 3.));
                ui.put(under, short);
                if res.clicked() {
                    self.select(name);
                }
            }
        }
        ui.add_space(4.);
        ui.label(RichText::new(t("Přidat vlastní", "Add your own")).font(controls::font(14., true)));
        ui.add_enabled_ui(idle, |ui| {
            layout::field(ui, t("Odkaz na GIF (Tenor, Giphy)", "GIF link (Tenor, Giphy)"), &mut self.link);
            let has = !self.link.trim().is_empty();
            if ui.add_enabled_ui(has, |ui| {
                primary(ui, if idle { t("Přidat z odkazu", "Add from link") } else { t("Přidávám…", "Adding…") })
            }).inner && !cfg!(test) {
                self.add_link(ui.ctx());
            }
            if layout::action_cell(ui, t("Vybrat z počítače", "Choose from PC"), false)
                && !cfg!(test)
                && let Some(files) = rfd::FileDialog::new().add_filter("GIF, PNG, JPG, WebP", &TYPES).pick_files()
            {
                self.add(ui.ctx(), files);
            }
            if self.own.contains(&self.choice)
                && layout::action_cell(ui, t("Odebrat vybraný", "Remove selected"), false)
            {
                // Only the app's own copy.
                let _ = fs::remove_file(Self::folder().join(&self.choice));
                self.sheets.remove(&self.choice);
                self.own.retain(|n| *n != self.choice);
                self.select(DEFAULT);
            }
        });
        if !self.note.is_empty() {
            ui.colored_label(if self.failed { RED } else { layout::green() }, &self.note);
        }
        controls::hint(ui, t(
            "Soubory sem můžeš i přetáhnout. Vlastní obrázky zůstávají jen v tomhle počítači.",
            "You can also drop files here. Your own pictures stay on this PC.",
        ));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn gif(path: &Path, frames: u32, ms: u32) {
        let mut out = image::codecs::gif::GifEncoder::new(fs::File::create(path).unwrap());
        for i in 0..frames {
            let color = if i % 2 == 0 { [255, 0, 0, 255] } else { [0, 0, 255, 255] };
            let frame = image::RgbaImage::from_pixel(40, 20, image::Rgba(color));
            out.encode_frame(image::Frame::from_parts(frame, 0, 0, image::Delay::from_numer_denom_ms(ms, 1))).unwrap();
        }
    }
    #[test]
    fn own_pictures_are_checked_and_shrunk() {
        let root = tempfile::tempdir().unwrap();
        let folder = root.path().join("Corner");
        let path = root.path().join("My cat.GIF");
        gif(&path, 4, 50);
        let strip = decode(&path).unwrap();
        assert_eq!(strip.image.size, [COLUMNS * SIDE as usize, SIDE as usize]);
        assert!((strip.ends[3] - 0.2).abs() < 0.001);
        assert_ne!(strip.image.pixels[0], strip.image.pixels[SIDE as usize]);
        assert_eq!(import(&path, &folder).unwrap(), "My cat.gif");
        assert_eq!(import(&path, &folder).unwrap(), "My cat 2.gif");
        let long = root.path().join("long.gif");
        gif(&long, 200, 40);
        let strip = decode(&long).unwrap();
        assert!(strip.ends.len() == 100 && (strip.ends[99] - 8.).abs() < 0.01);
        let still = root.path().join("still.png");
        image::RgbaImage::from_pixel(9, 30, image::Rgba([1, 2, 3, 255])).save(&still).unwrap();
        assert_eq!(decode(&still).unwrap().ends.len(), 1);
        let fake = root.path().join("fake.gif");
        fs::write(&fake, b"GIF89a nothing").unwrap();
        assert!(import(&fake, &folder).is_err());
        assert_eq!(own_files(&folder), ["My cat 2.gif", "My cat.gif"]);
    }
    #[test]
    fn frames_follow_their_own_delays() {
        let ends = [0.1, 0.5, 0.6];
        assert_eq!([0., 0.09, 0.2, 0.55, 0.65].map(|t| frame_at(&ends, t)), [0, 0, 1, 2, 0]);
        assert_eq!((frame_at(&[1.], 5.), frame_at(&[], 5.)), (0, 0));
        let sheet = image::load_from_memory(include_bytes!("../ui/corner.png")).unwrap();
        assert_eq!((sheet.width(), sheet.height()), (12 * 96, PETS.len() as u32 * 96));
    }
}
