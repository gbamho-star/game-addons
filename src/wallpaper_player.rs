//! Draws the wallpaper behind the desktop icons. A copy of the app started with
//! `ARGUMENT` does it, so it stays after the window closes. The wallpaper set in
//! Windows is never changed and shows again once this copy ends.
use super::{*, wallpaper::Choice};
use std::ptr::{null, null_mut};
use windows::{
    Win32::{
        Foundation::{HMODULE, HWND, RECT as Area},
        Graphics::{
            Direct3D::D3D_DRIVER_TYPE_HARDWARE,
            Direct3D11::*,
            Dxgi::{Common::*, *},
        },
        Media::MediaFoundation::*,
        System::Com::{CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx},
    },
    core::{BSTR, Interface},
};
use windows_sys::Win32::{
    Foundation::{ERROR_ALREADY_EXISTS, GetLastError, HWND as Window, LPARAM},
    Graphics::{Dwm::DwmFlush, Gdi::*},
    System::{
        LibraryLoader::GetModuleHandleW,
        Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS},
        Threading::CreateMutexW,
    },
    UI::HiDpi::{DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetProcessDpiAwarenessContext},
};

pub const ARGUMENT: &str = "--wallpaper";
pub const NAME: &str = "Game Addons wallpaper";
const CLASS: &str = "GameAddonsWallpaper";

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

/// The part of the chosen box that fills a screen without stretching. All in
/// fractions of the picture: left, top, right, bottom.
fn cover(crop: [f32; 4], size: [u32; 2], screen: [i32; 2]) -> [f32; 4] {
    let [mut x, mut y, mut w, mut h] = crop;
    let (width, height) = (size[0].max(1) as f32, size[1].max(1) as f32);
    let shape = screen[0].max(1) as f32 / screen[1].max(1) as f32;
    if w * width > h * height * shape {
        let new = h * height * shape / width;
        x += (w - new) / 2.;
        w = new;
    } else {
        let new = w * width / shape / height;
        y += (h - new) / 2.;
        h = new;
    }
    [x.max(0.), y.max(0.), (x + w).min(1.), (y + h).min(1.)]
}

/// Where the window goes: its parent and the icons it has to stay behind.
fn desktop() -> Option<(Window, Window)> {
    unsafe extern "system" fn each(window: Window, out: LPARAM) -> i32 {
        unsafe {
            if FindWindowExW(window, null_mut(), wide("SHELLDLL_DefView").as_ptr(), null()).is_null() {
                return 1;
            }
            *(out as *mut Window) = FindWindowExW(null_mut(), window, wide("WorkerW").as_ptr(), null());
            0
        }
    }
    unsafe {
        let program = FindWindowW(wide("Progman").as_ptr(), null());
        if program.is_null() {
            return None;
        }
        // Asks Explorer to split the icons from the background.
        SendMessageTimeoutW(program, 0x052c, 0xd, 1, SMTO_ABORTIFHUNG, 1000, null_mut());
        let icons = FindWindowExW(program, null_mut(), wide("SHELLDLL_DefView").as_ptr(), null());
        // Since Windows 11 24H2 everything is inside this one window.
        if GetWindowLongPtrW(program, GWL_EXSTYLE) as u32 & WS_EX_NOREDIRECTIONBITMAP != 0 {
            return (!icons.is_null()).then_some((program, icons));
        }
        let mut behind: Window = null_mut();
        EnumWindows(Some(each), &raw mut behind as LPARAM);
        (!behind.is_null()).then_some((behind, null_mut()))
    }
}
unsafe extern "system" fn procedure(window: Window, message: u32, w: usize, l: isize) -> isize {
    unsafe {
        match message {
            WM_NCHITTEST => HTTRANSPARENT as isize,
            WM_ERASEBKGND => 1,
            _ => DefWindowProcW(window, message, w, l),
        }
    }
}

struct Screen {
    window: Window,
    size: [i32; 2],
    chain: IDXGISwapChain1,
}
impl Drop for Screen {
    fn drop(&mut self) {
        unsafe { DestroyWindow(self.window) };
    }
}
impl Screen {
    fn new(device: &ID3D11Device, parent: Window, icons: Window, area: RECT) -> Result<Self> {
        let size = [area.right - area.left, area.bottom - area.top];
        unsafe {
            let mut outer = RECT::default();
            GetWindowRect(parent, &mut outer);
            // Made as a child from the start. Windows doesn't draw one that moves in later.
            // Layered children also need the entry in app.manifest.
            let window = CreateWindowExW(
                WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW,
                wide(CLASS).as_ptr(),
                wide(NAME).as_ptr(),
                WS_CHILD,
                area.left - outer.left,
                area.top - outer.top,
                size[0],
                size[1],
                parent,
                null_mut(),
                GetModuleHandleW(null()),
                null(),
            );
            if window.is_null() {
                return Err(format!("window {}", GetLastError()));
            }
            SetLayeredWindowAttributes(window, 0, 255, LWA_ALPHA);
            let make = || -> windows::core::Result<IDXGISwapChain1> {
                let factory: IDXGIFactory2 = device.cast::<IDXGIDevice>()?.GetAdapter()?.GetParent()?;
                let about = DXGI_SWAP_CHAIN_DESC1 {
                    Width: size[0] as u32,
                    Height: size[1] as u32,
                    Format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                    BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
                    BufferCount: 2,
                    SwapEffect: DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL,
                    ..Default::default()
                };
                factory.CreateSwapChainForHwnd(device, HWND(window), &about, None, None::<&IDXGIOutput>)
            };
            let chain = make().map_err(|e| {
                DestroyWindow(window);
                err(e)
            })?;
            SetWindowPos(window, icons, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
            Ok(Self { window, size, chain })
        }
    }
    fn back(&self) -> Result<ID3D11Texture2D> {
        unsafe { self.chain.GetBuffer(0).map_err(err) }
    }
    fn show(&self) -> Result<()> {
        unsafe {
            self.chain.Present(0, DXGI_PRESENT(0)).ok().map_err(err)?;
            // Hidden until there is something to see, so nothing flashes.
            ShowWindow(self.window, SW_SHOWNOACTIVATE);
        }
        Ok(())
    }
}

#[windows::core::implement(IMFMediaEngineNotify)]
struct Listener(Arc<AtomicBool>);
impl IMFMediaEngineNotify_Impl for Listener_Impl {
    fn EventNotify(&self, event: u32, _: usize, _: u32) -> windows::core::Result<()> {
        if event == MF_MEDIA_ENGINE_EVENT_ERROR.0 as u32 {
            self.0.store(true, SeqCst);
        }
        Ok(())
    }
}
struct Video {
    engine: IMFMediaEngine,
    failed: Arc<AtomicBool>,
    playing: bool,
    _manager: IMFDXGIDeviceManager,
}
impl Drop for Video {
    fn drop(&mut self) {
        unsafe {
            let _ = self.engine.Shutdown();
        }
    }
}
impl Video {
    fn new(device: &ID3D11Device, file: &Path) -> windows::core::Result<Self> {
        unsafe {
            device.cast::<ID3D11Multithread>()?.SetMultithreadProtected(true).as_bool();
            let (mut token, mut manager) = (0, None);
            MFCreateDXGIDeviceManager(&mut token, &mut manager)?;
            let manager = manager.unwrap();
            manager.ResetDevice(device, token)?;
            let failed = Arc::new(AtomicBool::new(false));
            let listener: IMFMediaEngineNotify = Listener(failed.clone()).into();
            let mut settings = None;
            MFCreateAttributes(&mut settings, 3)?;
            let settings = settings.unwrap();
            settings.SetUnknown(&MF_MEDIA_ENGINE_CALLBACK, &listener)?;
            settings.SetUnknown(&MF_MEDIA_ENGINE_DXGI_MANAGER, &manager)?;
            settings.SetUINT32(&MF_MEDIA_ENGINE_VIDEO_OUTPUT_FORMAT, DXGI_FORMAT_B8G8R8A8_UNORM.0 as u32)?;
            let factory: IMFMediaEngineClassFactory =
                CoCreateInstance(&CLSID_MFMediaEngineClassFactory, None, CLSCTX_INPROC_SERVER)?;
            let engine = factory.CreateInstance(0, &settings)?;
            engine.SetMuted(true)?;
            engine.SetLoop(true)?;
            engine.SetSource(&BSTR::from(file.to_string_lossy().as_ref()))?;
            engine.Play()?;
            Ok(Self { engine, failed, playing: true, _manager: manager })
        }
    }
    fn play(&mut self, on: bool) {
        if self.playing != on {
            self.playing = on;
            unsafe {
                let _ = if on { self.engine.Play() } else { self.engine.Pause() };
            }
        }
    }
}
enum Source {
    Picture(image::DynamicImage),
    Video(Video),
}
/// Everything on the desktop for one choice.
struct Stage {
    screens: Vec<Screen>,
    areas: Vec<[i32; 4]>,
    source: Source,
    context: ID3D11DeviceContext,
    device: ID3D11Device,
    parent: Window,
    /// The box of the last video frame.
    drawn: Option<[f32; 4]>,
}
fn areas() -> Vec<[i32; 4]> {
    monitors().iter().map(|r| [r.left, r.top, r.right, r.bottom]).collect()
}
impl Stage {
    fn new(choice: &Choice) -> Result<Self> {
        let (parent, icons) = desktop().ok_or("desktop")?;
        let (mut device, mut context) = (None, None);
        unsafe {
            D3D11CreateDevice(
                None::<&IDXGIAdapter>,
                D3D_DRIVER_TYPE_HARDWARE,
                HMODULE::default(),
                D3D11_CREATE_DEVICE_BGRA_SUPPORT | D3D11_CREATE_DEVICE_VIDEO_SUPPORT,
                None,
                D3D11_SDK_VERSION,
                Some(&mut device),
                None,
                Some(&mut context),
            )
            .map_err(err)?;
        }
        let (device, context) = (device.ok_or("device")?, context.ok_or("device")?);
        let file = choice.path();
        let source = if choice.video {
            Source::Video(Video::new(&device, &file).map_err(err)?)
        } else {
            Source::Picture(quant::pictures::read(&file)?)
        };
        let areas = areas();
        let screens = monitors()
            .into_iter()
            .map(|area| Screen::new(&device, parent, icons, area))
            .collect::<Result<Vec<_>>>()?;
        Ok(Self { screens, areas, source, context, device, parent, drawn: None })
    }
    fn alive(&self) -> bool {
        unsafe { IsWindow(self.parent) != 0 && self.screens.iter().all(|s| IsWindow(s.window) != 0) }
    }
    /// Pictures are drawn once, or again after the box moved.
    fn picture(&self, crop: [f32; 4]) -> Result<()> {
        let Source::Picture(image) = &self.source else { return Ok(()) };
        for screen in &self.screens {
            let size = [image.width(), image.height()];
            let [l, t, r, b] = cover(crop, size, screen.size);
            let (w, h) = (size[0] as f32, size[1] as f32);
            let part = image.crop_imm(
                (l * w) as u32,
                (t * h) as u32,
                (((r - l) * w) as u32).max(1),
                (((b - t) * h) as u32).max(1),
            );
            let mut pixels = image::DynamicImage::from(part.to_rgba8())
                .resize_exact(screen.size[0] as u32, screen.size[1] as u32, image::imageops::FilterType::CatmullRom)
                .into_rgba8();
            for p in pixels.pixels_mut() {
                p.0.swap(0, 2);
            }
            unsafe {
                self.context.UpdateSubresource(
                    &screen.back()?,
                    0,
                    None,
                    pixels.as_ptr().cast(),
                    screen.size[0] as u32 * 4,
                    0,
                );
            }
            screen.show()?;
        }
        Ok(())
    }
    /// True when a new frame was drawn.
    fn frame(&mut self, crop: [f32; 4]) -> Result<bool> {
        let Source::Video(video) = &self.source else { return Ok(false) };
        if video.failed.load(SeqCst) {
            return Err("video".into());
        }
        unsafe {
            self.device.GetDeviceRemovedReason().map_err(err)?;
            // The wrapped call hides whether the frame is new, so this asks directly.
            let mut time = 0i64;
            let new = (Interface::vtable(&video.engine).OnVideoStreamTick)(
                Interface::as_raw(&video.engine),
                &mut time,
            )
            .0 == 0;
            if !new && self.drawn.is_none_or(|old| old == crop) {
                return Ok(false);
            }
            let (mut w, mut h) = (0, 0);
            video.engine.GetNativeVideoSize(Some(&mut w), Some(&mut h)).map_err(err)?;
            for screen in &self.screens {
                let [left, top, right, bottom] = cover(crop, [w, h], screen.size);
                let from = MFVideoNormalizedRect { left, top, right, bottom };
                let to = Area { left: 0, top: 0, right: screen.size[0], bottom: screen.size[1] };
                video.engine
                    .TransferVideoFrame(&screen.back()?, Some(&from), &to, Some(&MFARGB::default()))
                    .map_err(err)?;
                screen.show()?;
            }
        }
        self.drawn = Some(crop);
        Ok(true)
    }
}

pub fn energy_saver() -> bool {
    let mut power = SYSTEM_POWER_STATUS::default();
    unsafe { GetSystemPowerStatus(&mut power) != 0 && power.SystemStatusFlag == 1 }
}
/// A game or another full window hides the desktop, so drawing would be wasted.
fn hidden() -> bool {
    unsafe {
        if energy_saver() {
            return true;
        }
        let front = GetForegroundWindow();
        if front.is_null() || front == GetShellWindow() || IsIconic(front) != 0 {
            return false;
        }
        let mut name = [0u16; 64];
        let n = GetClassNameW(front, name.as_mut_ptr(), 64).max(0) as usize;
        if ["Progman", "WorkerW"].contains(&String::from_utf16_lossy(&name[..n]).as_str()) {
            return false;
        }
        let mut area = RECT::default();
        let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        if GetWindowRect(front, &mut area) == 0
            || GetMonitorInfoW(MonitorFromWindow(front, MONITOR_DEFAULTTONEAREST), &mut info) == 0
        {
            return false;
        }
        let work = info.rcWork;
        // Only when no other screen could still show it.
        GetSystemMetrics(SM_CMONITORS) == 1
            && area.left <= work.left
            && area.top <= work.top
            && area.right >= work.right
            && area.bottom >= work.bottom
    }
}
fn messages() {
    unsafe {
        let mut message: MSG = std::mem::zeroed();
        while PeekMessageW(&mut message, null_mut(), 0, 0, PM_REMOVE) != 0 {
            TranslateMessage(&message);
            DispatchMessageW(&message);
        }
    }
}
fn rest(ms: u32) {
    // Explorer waits for answers from these windows, so messages end the pause.
    unsafe { MsgWaitForMultipleObjectsEx(0, null(), ms, QS_ALLINPUT, MWMO_INPUTAVAILABLE) };
}
/// The background copy. Ends once the wallpaper is turned off.
pub fn run() -> i32 {
    unsafe {
        let one = CreateMutexW(null(), 1, wide("Local\\GameAddonsWallpaper").as_ptr());
        if one.is_null() || GetLastError() == ERROR_ALREADY_EXISTS {
            return 0;
        }
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        if MFStartup(MF_VERSION, MFSTARTUP_FULL).is_err() {
            return 1;
        }
        let name = wide(CLASS);
        let class = WNDCLASSW {
            lpfnWndProc: Some(procedure),
            hInstance: GetModuleHandleW(null()),
            lpszClassName: name.as_ptr(),
            ..std::mem::zeroed()
        };
        RegisterClassW(&class);
    }
    let mut stage: Option<Stage> = None;
    let mut choice = Choice::default();
    let mut checked: Option<Instant> = None;
    let mut retry = Instant::now();
    let (mut fails, mut off, mut pause) = (0u32, 0, false);
    loop {
        messages();
        if checked.is_none_or(|t| t.elapsed() >= Duration::from_millis(500)) {
            checked = Some(Instant::now());
            let next: Choice = read("wallpaper");
            if next != choice {
                if (&next.file, next.on) != (&choice.file, choice.on) {
                    stage = None;
                    (fails, retry) = (0, Instant::now());
                }
                choice = next;
                if stage.as_ref().is_some_and(|s| s.picture(choice.crop).is_err()) {
                    stage = None;
                }
            }
            // Explorer restarted or the screens changed.
            if stage.as_ref().is_some_and(|s| !s.alive() || s.areas != areas()) {
                stage = None;
                retry = Instant::now() + Duration::from_secs(1);
            }
            pause = hidden();
            // Stays a little longer, in case it is turned on again.
            off = if choice.on { 0 } else { off + 1 };
            if off > 8 {
                let _ = system::set_autostart(NAME, None);
                return 0;
            }
        }
        if stage.is_none() && choice.on && fails < 10 && Instant::now() >= retry {
            match Stage::new(&choice).and_then(|s| s.picture(choice.crop).map(|()| s)) {
                Ok(new) => stage = Some(new),
                Err(e) => {
                    // Tests and bug reports can read it, nothing else does.
                    let _ = fs::write(dir().join("wallpaper-error.txt"), e);
                    fails += 1;
                    retry = Instant::now() + Duration::from_secs(3);
                }
            }
        }
        let Some(now) = &mut stage else {
            rest(200);
            continue;
        };
        if let Source::Video(video) = &mut now.source {
            video.play(!pause);
            match now.frame(choice.crop) {
                // Paused, but a moved box still has to show.
                _ if pause => rest(200),
                Ok(true) => {
                    fails = 0;
                    unsafe { DwmFlush() };
                }
                Ok(false) => rest(4),
                Err(e) => {
                    let _ = fs::write(dir().join("wallpaper-error.txt"), e);
                    stage = None;
                    fails += 1;
                    retry = Instant::now() + Duration::from_secs(3);
                }
            }
        } else {
            rest(500);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn other_screen_shapes_are_filled_without_stretching() {
        let near = |a: [f32; 4], b: [f32; 4]| a.iter().zip(b).all(|(x, y)| (x - y).abs() < 0.001);
        assert!(near(cover([0., 0., 1., 1.], [1920, 1080], [2560, 1440]), [0., 0., 1., 1.]));
        // An upright screen shows the middle of a wide picture.
        assert!(near(cover([0., 0., 1., 1.], [1600, 900], [900, 1600]), [0.3418, 0., 0.6582, 1.]));
        // A wide screen cuts the top and bottom of the box.
        assert!(near(cover([0.5, 0.5, 0.5, 0.5], [1000, 1000], [2000, 1000]), [0.5, 0.625, 1., 0.875]));
    }
}
