//! Pictures, videos and GIFs as the desktop wallpaper. This is the screen with
//! the drag box, `wallpaper_player.rs` draws the result behind the icons.
use super::{*, layout::{FIELD, MUTED, RED, primary, tr}};
use std::{io::BufRead, os::windows::process::CommandExt, process::Stdio, sync::atomic::AtomicU32};

const PICTURES: [&str; 5] = ["png", "jpg", "jpeg", "webp", "bmp"];
const VIDEOS: [&str; 8] = ["gif", "mp4", "mov", "m4v", "mkv", "webm", "avi", "wmv"];
/// Longest side of a converted video. More only costs power.
const WIDEST: u32 = 2560;
const WHOLE: [f32; 4] = [0., 0., 1., 1.];

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Choice {
    pub on: bool,
    pub video: bool,
    /// Name inside the app's folder.
    pub file: String,
    /// What the user picked, to show in the app.
    pub name: String,
    pub size: [u32; 2],
    /// The box: left, top, width and height in fractions of the picture.
    pub crop: [f32; 4],
}
impl Default for Choice {
    fn default() -> Self {
        Self { on: false, video: false, file: String::new(), name: String::new(), size: [16, 9], crop: WHOLE }
    }
}
fn folder() -> PathBuf {
    dir().join("Wallpaper")
}
impl Choice {
    pub fn path(&self) -> PathBuf {
        folder().join(&self.file)
    }
    /// Saves it and lets the background copy do the rest.
    fn save(&self) -> Result<()> {
        write("wallpaper", self)?;
        let exe = std::env::current_exe().map_err(err)?;
        let line = format!("\"{}\" {}", exe.display(), wallpaper_player::ARGUMENT);
        system::set_autostart(wallpaper_player::NAME, self.on.then_some(line.as_str()))?;
        if self.on {
            // Only one stays, a second one ends by itself.
            std::process::Command::new(exe)
                .arg(wallpaper_player::ARGUMENT)
                .creation_flags(0x08000000)
                .spawn()
                .map_err(err)?;
        }
        Ok(())
    }
}

/// Width of the box divided by its height, both in fractions of the picture.
fn ratio(size: [u32; 2], screen: f32) -> f32 {
    screen * size[1].max(1) as f32 / size[0].max(1) as f32
}
/// The largest box in the middle.
fn largest(k: f32) -> [f32; 4] {
    let w = k.min(1.);
    let h = (w / k).min(1.);
    [(1. - w) / 2., (1. - h) / 2., w, h]
}
fn moved([x, y, w, h]: [f32; 4], by: Vec2) -> [f32; 4] {
    [(x + by.x).clamp(0., (1. - w).max(0.)), (y + by.y).clamp(0., (1. - h).max(0.)), w, h]
}
/// Corners go left to right, top to bottom. The opposite one stays in place.
fn resized([x, y, w, h]: [f32; 4], corner: usize, to: Pos2, k: f32) -> [f32; 4] {
    let (right, bottom) = (corner % 2 == 1, corner / 2 == 1);
    let ax = if right { x } else { x + w };
    let ay = if bottom { y } else { y + h };
    let wide = if right { to.x - ax } else { ax - to.x };
    let high = if bottom { to.y - ay } else { ay - to.y };
    let room_x = if right { 1. - ax } else { ax };
    let room_y = if bottom { 1. - ay } else { ay };
    let most = room_x.min(room_y * k).max(0.01);
    let least = (0.1 * k.min(1.)).min(most);
    let w = wide.max(high * k).clamp(least, most);
    let h = w / k;
    [if right { ax } else { ax - w }, if bottom { ay } else { ay - h }, w, h]
}

#[derive(Default, Debug, PartialEq)]
struct Facts {
    codec: String,
    pixels: String,
    size: [u32; 2],
    turned: bool,
    seconds: f64,
}
fn facts(json: &V) -> Option<Facts> {
    let stream = json["streams"].get(0)?;
    let turned = stream["side_data_list"]
        .as_array()
        .is_some_and(|l| l.iter().any(|d| d["rotation"].as_f64().is_some_and(|r| r != 0.)));
    let side = |name: &str| stream[name].as_u64().filter(|n| *n > 0).map(|n| n as u32);
    Some(Facts {
        codec: stream["codec_name"].as_str()?.into(),
        pixels: stream["pix_fmt"].as_str().unwrap_or_default().into(),
        size: [side("width")?, side("height")?],
        turned,
        seconds: json["format"]["duration"].as_str().and_then(|s| s.parse().ok()).unwrap_or(0.),
    })
}
/// Windows plays these directly, everything else is converted first.
fn plays(facts: &Facts, ext: &str) -> bool {
    facts.codec == "h264"
        && ["yuv420p", "yuvj420p"].contains(&facts.pixels.as_str())
        && !facts.turned
        && ["mp4", "m4v", "mov"].contains(&ext)
        && facts.size[0].max(facts.size[1]) <= 3840
        && facts.size.iter().all(|n| n % 2 == 0)
}
/// How often a short clip is repeated, so the jump back to its start is rare.
fn repeats(seconds: f64) -> u32 {
    if seconds <= 0. { 0 } else { ((20. / seconds).ceil() as u32).clamp(1, 400) - 1 }
}
fn ffmpeg() -> std::process::Command {
    let mut cmd = engine::hidden(std::process::Command::new(engine::tool("ffmpeg.exe")));
    cmd.args(["-v", "error", "-y", "-nostdin", "-protocol_whitelist", "file,pipe"]);
    cmd
}
fn probe(path: &Path) -> Result<Facts> {
    let out = engine::hidden(std::process::Command::new(engine::tool("ffprobe.exe")))
        .args(["-v", "error", "-protocol_whitelist", "file", "-select_streams", "v:0", "-of", "json", "-show_entries"])
        .arg("stream=codec_name,pix_fmt,width,height:stream_side_data=rotation:format=duration")
        .arg(path)
        .output()
        .map_err(err)?;
    serde_json::from_slice(&out.stdout).ok().and_then(|v| facts(&v)).ok_or("file".into())
}

/// Shared with the thread that gets a file ready.
#[derive(Default)]
struct Progress {
    percent: AtomicU32,
    stop: AtomicBool,
}
/// Copies or converts the file into `to`. The user's own file is only read.
fn prepare(path: &Path, to: &Path, progress: &Progress) -> Result<(Choice, image::RgbaImage)> {
    let ext = path.extension().unwrap_or_default().to_string_lossy().to_lowercase();
    let id = uuid::Uuid::new_v4().simple().to_string();
    fs::create_dir_all(to).map_err(err)?;
    let mut choice = Choice {
        name: path.file_name().unwrap_or_default().to_string_lossy().into(),
        ..Default::default()
    };
    if PICTURES.contains(&ext.as_str()) {
        let image = quant::pictures::read(path)?;
        choice.size = [image.width(), image.height()];
        choice.file = format!("{id}.{ext}");
        fs::copy(path, choice.path_in(to)).map_err(err)?;
        return Ok((choice, image.thumbnail(1280, 1280).into_rgba8()));
    }
    if !VIDEOS.contains(&ext.as_str()) {
        return Err("type".into());
    }
    let facts = probe(path)?;
    choice.video = true;
    let direct = plays(&facts, &ext);
    choice.file = format!("{id}.{}", if direct { ext.as_str() } else { "mp4" });
    let target = choice.path_in(to);
    if direct {
        fs::copy(path, &target).map_err(err)?;
    } else {
        let again = repeats(facts.seconds);
        let total = facts.seconds * f64::from(again + 1);
        // Tiny GIFs are enlarged here, video chips refuse very small frames.
        let scale = format!(
            "scale=w='trunc(iw*max(1,min(640/iw,8))*min(1,{WIDEST}/max(iw*max(1,min(640/iw,8)),ih*max(1,min(640/iw,8))))/2)*2':h=-2:flags=lanczos,setsar=1,format=yuv420p"
        );
        let mut cmd = ffmpeg();
        if again > 0 {
            cmd.args(["-stream_loop", &again.to_string()]);
        }
        cmd.arg("-i").arg(path)
            .args(["-map", "0:v:0", "-an", "-sn", "-dn", "-vf", &scale, "-fpsmax", "60"])
            .args(["-c:v", "libx264", "-preset", "veryfast", "-crf", "20", "-movflags", "+faststart"])
            .args(["-progress", "pipe:1"])
            .arg(&target)
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        let mut child = cmd.spawn().map_err(err)?;
        for line in std::io::BufReader::new(child.stdout.take().ok_or("pipe")?).lines().map_while(std::result::Result::ok) {
            if progress.stop.load(SeqCst) {
                let _ = child.kill();
                break;
            }
            if let Some(us) = line.strip_prefix("out_time_us=").and_then(|t| t.parse::<f64>().ok()) && total > 0. {
                progress.percent.store((us / total / 10_000.).clamp(0., 99.) as u32, SeqCst);
            }
        }
        let good = child.wait().map_err(err)?.success();
        if progress.stop.load(SeqCst) || !good {
            let _ = fs::remove_file(&target);
            return Err(if good || progress.stop.load(SeqCst) { "stopped" } else { "file" }.into());
        }
    }
    let frame = first_frame(&target)?;
    choice.size = if direct { facts.size } else { probe(&target)?.size };
    Ok((choice, frame))
}
impl Choice {
    fn path_in(&self, folder: &Path) -> PathBuf {
        folder.join(&self.file)
    }
}
fn first_frame(path: &Path) -> Result<image::RgbaImage> {
    let out = ffmpeg()
        .arg("-i").arg(path)
        .args(["-frames:v", "1", "-vf", "scale='min(1280,iw)':-2", "-f", "image2pipe", "-c:v", "png", "pipe:1"])
        .stderr(Stdio::null())
        .output()
        .map_err(err)?;
    Ok(image::load_from_memory(&out.stdout).map_err(|_| "file")?.into_rgba8())
}
/// Removes copies that are no longer used. One still being played stays until next time.
fn tidy(folder: &Path, keep: &[&str]) {
    for file in fs::read_dir(folder).into_iter().flatten().flatten() {
        let name = file.file_name().to_string_lossy().into_owned();
        let own = Path::new(&name).file_stem().is_some_and(|s| uuid::Uuid::parse_str(&s.to_string_lossy()).is_ok());
        if own && !keep.contains(&name.as_str()) {
            let _ = fs::remove_file(file.path());
        }
    }
}
/// Shape of the main screen.
fn screen() -> [i32; 2] {
    if cfg!(test) {
        return [1920, 1080];
    }
    let all = monitors();
    all.iter()
        .find(|r| r.left == 0 && r.top == 0)
        .or(all.first())
        .map_or([1920, 1080], |r| [(r.right - r.left).max(1), (r.bottom - r.top).max(1)])
}

type Ready = Result<(Choice, image::RgbaImage)>;
#[derive(Default)]
pub struct Panel {
    loaded: bool,
    /// What is on the desktop now.
    now: Choice,
    /// What the screen shows.
    draft: Option<Choice>,
    picture: Option<TextureHandle>,
    job: Option<(mpsc::Receiver<Ready>, Arc<Progress>)>,
    /// The corner being dragged. 4 moves the whole box.
    grab: Option<usize>,
    note: String,
    failed: bool,
}
impl Panel {
    fn background(&mut self, ctx: &Context, job: impl FnOnce(&Progress) -> Ready + Send + 'static) {
        let (tx, rx) = mpsc::channel();
        let (ctx, progress) = (ctx.clone(), Arc::new(Progress::default()));
        self.note.clear();
        self.job = Some((rx, progress.clone()));
        std::thread::spawn(move || {
            let _ = tx.send(job(&progress));
            ctx.request_repaint();
        });
    }
    fn load(&mut self, ctx: &Context) {
        self.loaded = true;
        if cfg!(test) {
            let image = image::RgbaImage::from_fn(320, 240, |x, y| {
                image::Rgba([(x / 2) as u8, 90, (y / 2 + 100) as u8, 255])
            });
            let choice = Choice { size: [1600, 1200], name: "beach.mp4".into(), video: true, ..Default::default() };
            self.show(ctx, choice, image);
            return;
        }
        self.now = read("wallpaper");
        let now = self.now.clone();
        if !now.file.is_empty() && now.path().is_file() {
            self.background(ctx, move |_| {
                let image = if now.video {
                    first_frame(&now.path())?
                } else {
                    quant::pictures::read(&now.path())?.thumbnail(1280, 1280).into_rgba8()
                };
                Ok((now, image))
            });
        }
    }
    fn show(&mut self, ctx: &Context, mut choice: Choice, image: image::RgbaImage) {
        if choice.crop == WHOLE {
            let s = screen();
            choice.crop = largest(ratio(choice.size, s[0] as f32 / s[1] as f32));
        }
        let pixels = ColorImage::from_rgba_unmultiplied([image.width() as _, image.height() as _], &image);
        self.picture = Some(ctx.load_texture("wallpaper", pixels, Default::default()));
        self.draft = Some(choice);
    }
    fn open(&mut self, ctx: &Context, file: PathBuf) {
        self.background(ctx, move |p| prepare(&file, &folder(), p));
    }
    fn apply(&mut self, choice: Choice, en: bool) {
        self.failed = choice.save().is_err();
        self.note = if self.failed {
            tr(en, "Změna se nepovedla.", "Couldn't save that. Try again.").into()
        } else if choice.on {
            tr(en, "Hotovo. Je na ploše.", "Done. It's on your desktop.").into()
        } else {
            tr(en, "Vypnuto. Tvoje původní tapeta je zpátky.", "Turned off. Your old wallpaper is back.").into()
        };
        if !self.failed {
            tidy(&folder(), &[&choice.file]);
            self.now = choice;
        }
    }
    /// The picture with the box on top. Returns the size of the box in pixels.
    fn editor(&mut self, ui: &mut Ui, en: bool) {
        let (Some(choice), Some(picture)) = (&mut self.draft, &self.picture) else { return };
        let shape = screen();
        let k = ratio(choice.size, shape[0] as f32 / shape[1] as f32);
        let area = vec2(ui.available_width(), if controls::compact(ui) { 150. } else { 300. });
        let area = ui.allocate_space(area).1;
        ui.painter().rect_filled(area, 8, FIELD);
        let size = vec2(choice.size[0] as f32, choice.size[1] as f32);
        let room = area.shrink(10.);
        let rect = Rect::from_center_size(area.center(), size * (room.width() / size.x).min(room.height() / size.y));
        let res = ui
            .interact(rect.expand(9.), ui.id().with("wallpaper-box"), Sense::click_and_drag());
        res.widget_info(|| WidgetInfo::labeled(WidgetType::Other, true, tr(en, "Výřez tapety", "Wallpaper box")));
        let spot = |[x, y, w, h]: [f32; 4]| {
            Rect::from_min_size(rect.min + vec2(x, y) * rect.size(), vec2(w, h) * rect.size())
        };
        let corners = |r: Rect| [r.left_top(), r.right_top(), r.left_bottom(), r.right_bottom()];
        let near = |p: Pos2, frame: Rect| {
            corners(frame).iter().position(|c| c.distance(p) < 16.).or(frame.contains(p).then_some(4))
        };
        let frame = spot(choice.crop);
        if res.drag_started() {
            self.grab = ui.input(|i| i.pointer.press_origin()).and_then(|p| near(p, frame));
        }
        if let (true, Some(part), Some(p)) = (res.dragged(), self.grab, res.interact_pointer_pos()) {
            choice.crop = if part == 4 {
                moved(choice.crop, res.drag_delta() / rect.size())
            } else {
                resized(choice.crop, part, ((p - rect.min) / rect.size()).to_pos2(), k)
            };
        }
        if res.drag_stopped() {
            self.grab = None;
        }
        if res.has_focus() {
            // Arrow keys move it for everyone who doesn't use a mouse.
            let by = ui.input(|i| {
                let on = |key| i.key_pressed(key) as i32 as f32;
                vec2(
                    on(Key::ArrowRight) - on(Key::ArrowLeft),
                    on(Key::ArrowDown) - on(Key::ArrowUp),
                ) * 0.02
            });
            choice.crop = moved(choice.crop, by);
        }
        if let Some(part) = self.grab.or(res.hover_pos().and_then(|p| near(p, frame))) {
            ui.ctx().set_cursor_icon(match part {
                0 | 3 => CursorIcon::ResizeNwSe,
                1 | 2 => CursorIcon::ResizeNeSw,
                _ => CursorIcon::Move,
            });
        }
        let frame = spot(choice.crop);
        let p = ui.painter().with_clip_rect(area);
        let all = Rect::from_min_max(pos2(0., 0.), pos2(1., 1.));
        p.image(picture.id(), rect, all, Color32::WHITE);
        let dim = Color32::from_black_alpha(165);
        for r in [
            rect.with_max_y(frame.top()),
            rect.with_min_y(frame.bottom()),
            Rect::from_x_y_ranges(rect.left()..=frame.left(), frame.y_range()),
            Rect::from_x_y_ranges(frame.right()..=rect.right(), frame.y_range()),
        ] {
            p.rect_filled(r, 0, dim);
        }
        p.rect_stroke(frame, 0, Stroke::new(2.0_f32, layout::green()), StrokeKind::Middle);
        for c in corners(frame) {
            p.circle(c, 6., layout::green(), Stroke::new(2.0_f32, Color32::BLACK));
        }
        let [_, _, w, h] = choice.crop;
        let text = format!("{} × {}", (w * size.x).round(), (h * size.y).round());
        let line = controls::single_line(
            ui,
            &format!("{text}   {}", choice.name),
            controls::font(12.5, true),
            MUTED,
            ui.available_width(),
        );
        let at = ui.allocate_space(vec2(ui.available_width(), line.size().y)).1;
        ui.painter().galley(at.min, line, MUTED);
    }
    pub fn ui(&mut self, ui: &mut Ui, en: bool) {
        let t = |cs, e| tr(en, cs, e);
        if !self.loaded {
            self.load(ui.ctx());
        }
        if let Some(done) = self.job.as_ref().and_then(|(rx, _)| rx.try_recv().ok()) {
            self.job = None;
            match done {
                Ok((choice, image)) => self.show(ui.ctx(), choice, image),
                Err(e) if e == "stopped" => {}
                Err(e) => {
                    self.failed = true;
                    self.note = if e == "type" {
                        t("Tenhle typ souboru nejde použít. Zkus JPG, PNG, GIF nebo MP4.", "Can't use that type of file. Try a JPG, PNG, GIF or MP4.")
                    } else {
                        t("Tenhle soubor nejde otevřít. Zkus jiný.", "Couldn't open that file. Try another one.")
                    }
                    .into();
                }
            }
        }
        let dropped = ui.input(|i| i.raw.dropped_files.iter().find_map(|f| f.path.clone()));
        if let Some(file) = dropped
            && self.job.is_none()
        {
            self.open(ui.ctx(), file);
        }
        if let Some((_, progress)) = &self.job {
            let percent = progress.percent.load(SeqCst);
            let text = t("Připravuji…", "Getting it ready…");
            ui.label(if percent > 0 { format!("{text} {percent} %") } else { text.into() });
            ui.ctx().request_repaint_after(Duration::from_millis(250));
            if percent > 0 && layout::action_cell(ui, t("Zastavit", "Stop"), false) {
                progress.stop.store(true, SeqCst);
            }
            return;
        }
        self.editor(ui, en);
        if let Some(draft) = &self.draft {
            controls::hint(ui, t(
                "Tažením rámeček posuneš, za roh změníš jeho velikost. Na ploše bude jen to uvnitř.",
                "Drag the box to move it, or drag a corner to resize it. Only what's inside goes on your desktop.",
            ));
            let next = Choice { on: true, ..draft.clone() };
            if ui.add_enabled_ui(next != self.now, |ui| {
                primary(ui, t("Nastavit jako tapetu", "Set as wallpaper"))
            }).inner && !cfg!(test) {
                self.apply(next, en);
            }
        }
        let empty = self.draft.is_none();
        if layout::action_cell(ui, t("Vybrat obrázek, video nebo GIF", "Choose a picture, video or GIF"), empty)
            && !cfg!(test)
            && let Some(file) = rfd::FileDialog::new()
                .add_filter(t("Obrázky, videa a GIFy", "Pictures, videos and GIFs"), &[&PICTURES[..], &VIDEOS[..]].concat())
                .pick_file()
        {
            self.open(ui.ctx(), file);
        }
        if self.now.on && layout::action_cell(ui, t("Vypnout", "Turn off"), false) {
            let off = Choice { on: false, ..self.now.clone() };
            self.apply(off, en);
        }
        if self.now.on && self.now.video && !cfg!(test) && wallpaper_player::energy_saver() {
            ui.label(t(
                "Video teď stojí, protože je zapnutý spořič energie. Připoj nabíječku nebo ho vypni.",
                "The video is paused because Energy saver is on. Plug in your PC or turn Energy saver off.",
            ));
        }
        if !self.note.is_empty() {
            ui.colored_label(if self.failed { RED } else { layout::green() }, &self.note);
        }
        controls::hint(ui, t(
            "Soubor sem můžeš i přetáhnout. Videa hrají bez zvuku a při hraní her nebo se spořičem energie se zastaví. Tapeta ve Windows se nemění.",
            "You can also drop a file here. Videos play without sound and pause during games or on Energy saver. Your Windows wallpaper stays saved and comes back when you turn this off.",
        ));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn near(a: [f32; 4], b: [f32; 4]) -> bool {
        a.iter().zip(b).all(|(x, y)| (x - y).abs() < 0.001)
    }
    #[test]
    fn box_keeps_the_screen_shape_and_stays_inside() {
        let screen = 16. / 9.;
        for size in [[1920, 1080], [1000, 1000], [600, 2400], [5000, 700]] {
            let k = ratio(size, screen);
            let start = largest(k);
            for corner in 0..4 {
                for to in [pos2(-3., -3.), pos2(0.4, 0.6), pos2(0.9, 0.1), pos2(4., 4.)] {
                    let b = resized(start, corner, to, k);
                    let shape = b[2] * size[0] as f32 / (b[3] * size[1] as f32);
                    assert!((shape - screen).abs() < 0.01, "{size:?} {corner} {to:?} {b:?}");
                    let b = moved(b, vec2(0.7, -2.));
                    assert!(b[0] >= -0.001 && b[1] >= -0.001 && b[0] + b[2] <= 1.001 && b[1] + b[3] <= 1.001);
                    assert!(b[2] > 0.005);
                }
            }
        }
        assert!(near(largest(1.), WHOLE));
        // Dragging the bottom right corner keeps the top left one in place.
        assert!(near(resized(WHOLE, 3, pos2(0.5, 0.2), 1.), [0., 0., 0.5, 0.5]));
        assert!(near(resized(WHOLE, 0, pos2(0.5, 0.8), 1.), [0.5, 0.5, 0.5, 0.5]));
    }
    #[test]
    fn only_simple_videos_play_without_converting() {
        let v = json!({"streams":[{"codec_name":"h264","pix_fmt":"yuv420p","width":1920,"height":1080}],"format":{"duration":"3.5"}});
        let mut f = facts(&v).unwrap();
        assert_eq!((f.size, f.seconds), ([1920, 1080], 3.5));
        assert!(plays(&f, "mp4") && !plays(&f, "mkv"));
        f.turned = true;
        assert!(!plays(&f, "mp4"));
        let v = json!({"streams":[{"codec_name":"h264","width":2,"height":2,"side_data_list":[{"rotation":-90}]}]});
        assert!(facts(&v).unwrap().turned);
        assert_eq!(facts(&json!({"streams":[]})), None);
        assert_eq!([0., 0.5, 7., 20., 90.].map(repeats), [0, 39, 2, 0, 0]);
        assert_eq!(serde_json::from_str::<Choice>("{}").unwrap(), Choice::default());
    }
    #[test]
    fn unused_copies_are_removed_and_other_files_stay() {
        let root = tempfile::tempdir().unwrap();
        let names = ["a", "b"].map(|_| format!("{}.mp4", uuid::Uuid::new_v4().simple()));
        for n in names.iter().map(String::as_str).chain(["mine.mp4"]) {
            fs::write(root.path().join(n), "x").unwrap();
        }
        tidy(root.path(), &[&names[0]]);
        assert!(root.path().join(&names[0]).exists() && root.path().join("mine.mp4").exists());
        assert!(!root.path().join(&names[1]).exists());
    }
    #[test]
    #[ignore = "Requires the bundled ffmpeg"]
    fn gifs_pictures_and_videos_are_prepared() {
        let root = tempfile::tempdir().unwrap();
        let (gif, png, to) = (root.path().join("a b.gif"), root.path().join("p.png"), root.path().join("out"));
        let make = |args: &[&str], out: &Path| assert!(ffmpeg().args(["-f", "lavfi", "-i"]).args(args).arg(out).status().unwrap().success());
        make(&["testsrc=size=101x77:rate=10:duration=1"], &gif);
        make(&["testsrc=size=300x200", "-frames:v", "1"], &png);
        let progress = Progress::default();
        let (choice, frame) = prepare(&gif, &to, &progress).unwrap();
        assert!(choice.video && choice.file.ends_with(".mp4") && frame.width() > 0);
        let f = probe(&choice.path_in(&to)).unwrap();
        assert!(plays(&f, "mp4") && f.size[0] >= 600 && (f.seconds - 20.).abs() < 0.5, "{f:?}");
        let (second, _) = prepare(&choice.path_in(&to), &to, &progress).unwrap();
        assert_eq!(second.size, f.size);
        let (choice, _) = prepare(&png, &to, &progress).unwrap();
        assert_eq!((choice.video, choice.size), (false, [300, 200]));
        fs::write(root.path().join("x.mp4"), "no").unwrap();
        assert!(prepare(&root.path().join("x.mp4"), &to, &progress).is_err());
        progress.stop.store(true, SeqCst);
        assert_eq!(prepare(&gif, &to, &progress).unwrap_err(), "stopped");
    }
}
