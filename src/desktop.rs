use crate::engine::Wake;
use crate::model::*;
use std::sync::mpsc;

#[cfg_attr(not(windows), allow(dead_code))]
pub enum Action {
    Show,
    Quit,
    Bar(bool),
    Float(bool),
    FloatPos(i32, i32),
    FloatLock(bool),
    FloatReset,
    Problem(String),
}

#[derive(Default)]
#[cfg_attr(not(windows), allow(dead_code))]
pub struct Display {
    pub config: Config,
    pub rates: [Option<Flow>; 3],
    pub totals: [Option<Flow>; 4],
    pub left: Option<u64>,
    pub sparkline: Vec<Flow>,
    pub notices: Vec<String>,
}

pub struct Desktop {
    pub send: mpsc::Sender<Option<Display>>,
    pub events: mpsc::Receiver<Action>,
    pub worker: Option<std::thread::JoinHandle<()>>,
    #[cfg(windows)]
    pub signal: isize,
}

impl Desktop {
    pub fn start(ctx: Wake) -> Self {
        let (send, recv) = mpsc::channel();
        let (tx, events) = mpsc::channel();
        #[cfg(windows)]
        let signal = unsafe {
            windows_sys::Win32::System::Threading::CreateEventW(
                std::ptr::null(),
                0,
                0,
                std::ptr::null(),
            ) as isize
        };
        #[cfg(windows)]
        let worker = Some(std::thread::spawn(move || win::run(ctx, recv, tx, signal)));
        #[cfg(not(windows))]
        let worker = {
            let _ = (ctx, recv, tx);
            None
        };
        Self {
            send,
            events,
            worker,
            #[cfg(windows)]
            signal,
        }
    }

    pub fn update(&self, value: Option<Display>) {
        let _ = self.send.send(value);
        #[cfg(windows)]
        if self.signal != 0 {
            // Handle is closed only after the widget thread has finished.
            unsafe {
                windows_sys::Win32::System::Threading::SetEvent(self.signal as _);
            }
        }
    }
}

impl Drop for Desktop {
    fn drop(&mut self) {
        self.update(None);
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
        #[cfg(windows)]
        if self.signal != 0 {
            unsafe {
                windows_sys::Win32::Foundation::CloseHandle(self.signal as _);
            }
        }
    }
}

/// Draw the two folded ribbons locally for the title bar, sidebar and tray.
pub fn logo(n: usize) -> Vec<u8> {
    let mut pixels = Vec::with_capacity(n * n * 4);
    // Coordinates are normalized; 3x3 subpixel coverage keeps the tray sizes legible.
    let triangles = [
        ([(0.02, 0.83), (0.50, 0.45), (0.22, 0.16)], [74, 110, 244]),
        ([(0.22, 0.16), (0.50, 0.45), (0.75, 0.38)], [101, 149, 255]),
        ([(0.02, 0.83), (0.50, 0.45), (0.31, 0.49)], [122, 180, 255]),
        ([(0.25, 0.62), (0.50, 0.55), (0.78, 0.84)], [38, 203, 165]),
        ([(0.50, 0.55), (0.78, 0.84), (0.98, 0.17)], [21, 184, 161]),
        ([(0.50, 0.55), (0.98, 0.17), (0.69, 0.51)], [100, 214, 228]),
    ];
    let cross = |(a, b): (f32, f32), (c, d): (f32, f32), u: f32, v: f32| {
        (c - a) * (v - b) - (d - b) * (u - a)
    };
    for y in 0..n {
        for x in 0..n {
            let (mut r, mut g, mut b, mut count) = (0, 0, 0, 0);
            for k in 0..9 {
                let u = (x as f32 + ((k % 3) as f32 + 0.5) / 3.) / n as f32;
                let v = (y as f32 + ((k / 3) as f32 + 0.5) / 3.) / n as f32;
                for ([a, z, c], [red, green, blue]) in triangles {
                    let e = [cross(a, z, u, v), cross(z, c, u, v), cross(c, a, u, v)];
                    if e.iter().all(|v| *v >= 0.) || e.iter().all(|v| *v <= 0.) {
                        r += red;
                        g += green;
                        b += blue;
                        count += 1;
                        break;
                    }
                }
            }
            let den = count.max(1);
            pixels.extend([
                (r / den) as u8,
                (g / den) as u8,
                (b / den) as u8,
                (255 * count / 9) as u8,
            ]);
        }
    }
    pixels
}

#[cfg(windows)]
mod win {
    use super::*;
    use crate::platform::wide;
    use std::{cell::RefCell, ptr::null_mut};
    use windows_sys::Win32::{
        Foundation::*,
        Graphics::Gdi::*,
        System::{LibraryLoader::GetModuleHandleW, Registry::*},
        UI::{
            HiDpi::{
                DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, GetDpiForWindow,
                SetThreadDpiAwarenessContext,
            },
            Input::KeyboardAndMouse::{
                ReleaseCapture, TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent,
            },
            Shell::*,
            WindowsAndMessaging::*,
        },
    };

    const NOTIFY: u32 = WM_APP + 1;
    const WM_MOUSELEAVE_MSG: u32 = 0x02A3;
    const WM_DISPLAYCHANGE_MSG: u32 = 0x007E;
    const SHADOW_PAD_DIP: f32 = 8.0;

    struct MetricRow {
        arrow: Option<bool>, // Some(false) = down, Some(true) = up, None = stat
        tag: &'static str,
        num: String,
        unit: String,
        accent: [u8; 3],
    }

    struct State {
        ctx: Wake,
        tx: mpsc::Sender<Action>,
        display: Display,
        floating: HWND,
        bar: HWND,
        hover_float: bool,
        hover_bar: bool,
        float_pos: Option<(i32, i32)>,
        system_light_taskbar: bool,
        system_light_apps: bool,
    }

    thread_local! {
        static STATE: RefCell<Option<State>> = const { RefCell::new(None) };
        static RESTART: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
        static THEME_DIRTY: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
        static DISPLAY_DIRTY: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
        static TRAY_MESSAGE: u32 = unsafe { RegisterWindowMessageW(wide("TaskbarCreated").as_ptr()) };
    }

    fn tray_tooltip(d: &Display) -> String {
        if let Some(f) = d.rates[1] {
            format!("ClashFlux\n代理 ↓ {}  ↑ {}", speed(f.down), speed(f.up))
        } else if let Some(f) = d.rates[0] {
            format!("ClashFlux\n网卡 ↓ {}  ↑ {}", speed(f.down), speed(f.up))
        } else {
            "ClashFlux · 点击打开，右键菜单".into()
        }
    }

    fn emit(action: Action) {
        STATE.with_borrow(|s| {
            if let Some(s) = s {
                let _ = s.tx.send(action);
                s.ctx.notify();
            }
        });
    }

    unsafe fn reg_dword(subkey: &str, value: &str) -> Option<u32> {
        let mut data = 0u32;
        let mut size = size_of::<u32>() as u32;
        let status = unsafe {
            RegGetValueW(
                HKEY_CURRENT_USER,
                wide(subkey).as_ptr(),
                wide(value).as_ptr(),
                RRF_RT_REG_DWORD,
                null_mut(),
                (&mut data as *mut u32).cast(),
                &mut size,
            )
        };
        (status == 0).then_some(data)
    }

    fn read_system_themes() -> (bool, bool) {
        let key = r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize";
        unsafe {
            let taskbar_light = reg_dword(key, "SystemUsesLightTheme").unwrap_or(0) != 0;
            let apps_light = reg_dword(key, "AppsUseLightTheme").unwrap_or(0) != 0;
            (taskbar_light, apps_light)
        }
    }

    fn floating_is_light(cfg: &Config, system_light_apps: bool) -> bool {
        match cfg.theme {
            1 => true,
            2 => false,
            _ => system_light_apps,
        }
    }

    fn format_split(f: Option<u64>, unit: usize, is_speed: bool) -> (String, String) {
        let Some(v) = f else {
            return ("—".into(), String::new());
        };
        let raw = match unit {
            1 => format!("{:.1} KB", v as f64 / 1024.),
            2 => format!("{:.2} MB", v as f64 / 1048576.),
            _ => bytes(v),
        };
        let (num, u) = raw.split_once(' ').unwrap_or((raw.as_str(), ""));
        let mut unit_str = u.to_owned();
        if is_speed && !unit_str.is_empty() {
            unit_str.push_str("/s");
        }
        (num.to_owned(), unit_str)
    }

    fn build_rows(d: &Display, c: &Widget) -> Vec<MetricRow> {
        let mut rows = Vec::new();
        let both_scopes = (c.items[0] || c.items[1]) && (c.items[2] || c.items[3]);
        for (i, on) in c.items.iter().enumerate() {
            if !on {
                continue;
            }
            let (arrow, tag) = match i {
                0 => (Some(false), if both_scopes { "代" } else { "" }),
                1 => (Some(true), if both_scopes { "代" } else { "" }),
                2 => (Some(false), if both_scopes { "全" } else { "" }),
                3 => (Some(true), if both_scopes { "全" } else { "" }),
                4 => (None, "日"),
                5 => (None, "月"),
                _ => (None, "余"),
            };
            let v = match i {
                0..=3 => {
                    d.rates[usize::from(i < 2)].map(|v| if i % 2 == 0 { v.down } else { v.up })
                }
                4 => d.totals[0].map(Flow::total),
                5 => d.totals[2].map(Flow::total),
                _ => d.left,
            };
            let (num, unit) = format_split(v, if i < 4 { c.unit } else { 0 }, i < 4);
            rows.push(MetricRow {
                arrow,
                tag,
                num,
                unit,
                accent: c.colors[i % 2],
            });
        }
        if rows.is_empty() {
            let (num, unit) = format_split(d.rates[1].map(|v| v.down), c.unit, true);
            rows.push(MetricRow {
                arrow: Some(false),
                tag: "",
                num,
                unit,
                accent: c.colors[0],
            });
        }
        rows
    }

    #[derive(Clone, Copy)]
    struct RectF {
        left: f32,
        top: f32,
        right: f32,
        bottom: f32,
    }

    #[derive(Clone, Copy)]
    struct PanelStyle {
        radius: f32,
        top_rgb: [u8; 3],
        bot_rgb: [u8; 3],
        fill_alpha: f32,
        border_rgb: [u8; 3],
        border_top_a: f32,
        border_bot_a: f32,
        shadow: Option<(f32, f32, f32)>,
    }

    #[derive(Clone, Copy)]
    struct RowFonts {
        num: HFONT,
        unit: HFONT,
        tag: HFONT,
        num_rgb: [u8; 3],
        unit_rgb: [u8; 3],
        on_light: bool,
    }

    #[derive(Clone, Copy)]
    struct TextBox {
        x: i32,
        y: i32,
        w: i32,
        h: i32,
    }

    /// Premultiplied 32-bit BGRA surface backed by a Win32 top-down DIBSection.
    struct DibSurface {
        dc: HDC,
        bmp: HBITMAP,
        old: HGDIOBJ,
        bits: *mut u8,
        w: i32,
        h: i32,
    }

    impl DibSurface {
        unsafe fn new(w: i32, h: i32) -> Option<Self> {
            if w <= 0 || h <= 0 {
                return None;
            }
            unsafe {
                let dc = CreateCompatibleDC(null_mut());
                if dc.is_null() {
                    return None;
                }
                let bmi = BITMAPINFO {
                    bmiHeader: BITMAPINFOHEADER {
                        biSize: size_of::<BITMAPINFOHEADER>() as u32,
                        biWidth: w,
                        biHeight: -h, // top-down DIB
                        biPlanes: 1,
                        biBitCount: 32,
                        biCompression: BI_RGB,
                        ..Default::default()
                    },
                    ..Default::default()
                };
                let mut raw: *mut core::ffi::c_void = null_mut();
                let bmp = CreateDIBSection(dc, &bmi, DIB_RGB_COLORS, &mut raw, null_mut(), 0);
                if bmp.is_null() || raw.is_null() {
                    DeleteDC(dc);
                    return None;
                }
                let old = SelectObject(dc, bmp);
                let len = (w as usize) * (h as usize) * 4;
                core::ptr::write_bytes(raw.cast::<u8>(), 0, len);
                Some(Self {
                    dc,
                    bmp,
                    old,
                    bits: raw.cast(),
                    w,
                    h,
                })
            }
        }

        fn pixels_mut(&mut self) -> &mut [u8] {
            unsafe { core::slice::from_raw_parts_mut(self.bits, (self.w * self.h * 4) as usize) }
        }

        fn pixels(&self) -> &[u8] {
            unsafe { core::slice::from_raw_parts(self.bits, (self.w * self.h * 4) as usize) }
        }

        /// Porter-Duff SRC_OVER onto premultiplied BGRA pixel.
        #[inline]
        fn blend_px(&mut self, x: i32, y: i32, r: u8, g: u8, b: u8, a: f32) {
            if x < 0 || y < 0 || x >= self.w || y >= self.h || a <= 0.001 {
                return;
            }
            let sa = a.clamp(0., 1.);
            let inv = 1. - sa;
            let idx = ((y * self.w + x) * 4) as usize;
            let px = self.pixels_mut();
            let sb = b as f32 * sa;
            let sg = g as f32 * sa;
            let sr = r as f32 * sa;
            let db = px[idx] as f32;
            let dg = px[idx + 1] as f32;
            let dr = px[idx + 2] as f32;
            let da = px[idx + 3] as f32 / 255.;
            let out_a = (sa + da * inv).clamp(0., 1.);
            px[idx] = (sb + db * inv).round().clamp(0., 255.) as u8;
            px[idx + 1] = (sg + dg * inv).round().clamp(0., 255.) as u8;
            px[idx + 2] = (sr + dr * inv).round().clamp(0., 255.) as u8;
            px[idx + 3] = (out_a * 255.).round().clamp(0., 255.) as u8;
        }

        fn fill_round_rect_panel(&mut self, rect: RectF, style: PanelStyle) {
            let cx = (rect.left + rect.right) * 0.5;
            let cy = (rect.top + rect.bottom) * 0.5;
            let hx = (rect.right - rect.left) * 0.5;
            let hy = (rect.bottom - rect.top) * 0.5;
            let h_inv = 1.0 / (rect.bottom - rect.top).max(1.0);
            for y in 0..self.h {
                let py = y as f32 + 0.5;
                let t = ((py - rect.top) * h_inv).clamp(0., 1.);
                let fr = (style.top_rgb[0] as f32
                    + (style.bot_rgb[0] as f32 - style.top_rgb[0] as f32) * t)
                    as u8;
                let fg = (style.top_rgb[1] as f32
                    + (style.bot_rgb[1] as f32 - style.top_rgb[1] as f32) * t)
                    as u8;
                let fb = (style.top_rgb[2] as f32
                    + (style.bot_rgb[2] as f32 - style.top_rgb[2] as f32) * t)
                    as u8;
                let ba = style.border_top_a + (style.border_bot_a - style.border_top_a) * t;
                for x in 0..self.w {
                    let px = x as f32 + 0.5;
                    let d = sd_round_rect(px, py, cx, cy, hx, hy, style.radius);
                    if let Some((sy, blur, peak)) = style.shadow
                        && d > -1.0
                    {
                        let ds = sd_round_rect(px, py - sy, cx, cy, hx, hy, style.radius);
                        if ds > -0.5 {
                            let u = (ds.max(0.) / blur).min(2.5);
                            let sa = peak * (-u * u * 1.9).exp();
                            if sa > 0.003 {
                                self.blend_px(x, y, 6, 10, 18, sa);
                            }
                        }
                    }
                    let cov = (0.5 - d).clamp(0., 1.);
                    if cov > 0.001 {
                        self.blend_px(x, y, fr, fg, fb, style.fill_alpha * cov);
                        let rim_dist = (d + 0.55).abs();
                        if rim_dist < 0.9 {
                            let rim = (1.0 - rim_dist / 0.9) * cov;
                            self.blend_px(
                                x,
                                y,
                                style.border_rgb[0],
                                style.border_rgb[1],
                                style.border_rgb[2],
                                ba * rim,
                            );
                        }
                    }
                }
            }
        }

        fn draw_aa_segment(
            &mut self,
            a: (f32, f32),
            b: (f32, f32),
            thickness: f32,
            rgb: [u8; 3],
            alpha: f32,
        ) {
            let (x0, y0) = a;
            let (x1, y1) = b;
            let half = thickness * 0.5;
            let pad = half + 1.2;
            let min_x = (x0.min(x1) - pad).floor().max(0.) as i32;
            let max_x = (x0.max(x1) + pad).ceil().min((self.w - 1) as f32) as i32;
            let min_y = (y0.min(y1) - pad).floor().max(0.) as i32;
            let max_y = (y0.max(y1) + pad).ceil().min((self.h - 1) as f32) as i32;
            let vx = x1 - x0;
            let vy = y1 - y0;
            let len2 = (vx * vx + vy * vy).max(1e-6);
            for y in min_y..=max_y {
                let py = y as f32 + 0.5;
                for x in min_x..=max_x {
                    let px = x as f32 + 0.5;
                    let t = (((px - x0) * vx + (py - y0) * vy) / len2).clamp(0., 1.);
                    let dx = px - (x0 + vx * t);
                    let dy = py - (y0 + vy * t);
                    let dist = (dx * dx + dy * dy).sqrt() - half;
                    let cov = (0.6 - dist).clamp(0., 1.);
                    if cov > 0.002 {
                        self.blend_px(x, y, rgb[0], rgb[1], rgb[2], alpha * cov);
                    }
                }
            }
        }

        fn draw_aa_circle(&mut self, cx: f32, cy: f32, radius: f32, rgb: [u8; 3], alpha: f32) {
            let min_x = (cx - radius - 1.5).floor().max(0.) as i32;
            let max_x = (cx + radius + 1.5).ceil().min((self.w - 1) as f32) as i32;
            let min_y = (cy - radius - 1.5).floor().max(0.) as i32;
            let max_y = (cy + radius + 1.5).ceil().min((self.h - 1) as f32) as i32;
            for y in min_y..=max_y {
                let py = y as f32 + 0.5;
                for x in min_x..=max_x {
                    let px = x as f32 + 0.5;
                    let dist = ((px - cx).powi(2) + (py - cy).powi(2)).sqrt() - radius;
                    let cov = (0.5 - dist).clamp(0., 1.);
                    if cov > 0.002 {
                        self.blend_px(x, y, rgb[0], rgb[1], rgb[2], alpha * cov);
                    }
                }
            }
        }

        fn draw_arrow(&mut self, cx: f32, cy: f32, up: bool, scale: f32, rgb: [u8; 3]) {
            let half_h = 4.5 * scale;
            let wing = 3.2 * scale;
            let thick = (1.55 * scale).max(1.4);
            if up {
                self.draw_aa_segment((cx, cy + half_h), (cx, cy - half_h), thick, rgb, 1.0);
                self.draw_aa_segment(
                    (cx - wing, cy - half_h + wing),
                    (cx, cy - half_h),
                    thick,
                    rgb,
                    1.0,
                );
                self.draw_aa_segment(
                    (cx + wing, cy - half_h + wing),
                    (cx, cy - half_h),
                    thick,
                    rgb,
                    1.0,
                );
            } else {
                self.draw_aa_segment((cx, cy - half_h), (cx, cy + half_h), thick, rgb, 1.0);
                self.draw_aa_segment(
                    (cx - wing, cy + half_h - wing),
                    (cx, cy + half_h),
                    thick,
                    rgb,
                    1.0,
                );
                self.draw_aa_segment(
                    (cx + wing, cy + half_h - wing),
                    (cx, cy + half_h),
                    thick,
                    rgb,
                    1.0,
                );
            }
        }

        /// Rasterize crisp opaque text via GDI ANTIALIASED_QUALITY white-on-black mask
        /// and composite with SRC_OVER so text never bleeds underlying wallpaper/windows.
        unsafe fn draw_text_opaque(
            &mut self,
            text: &str,
            font: HFONT,
            area: TextBox,
            rgb: [u8; 3],
            align_flags: u32,
        ) -> i32 {
            if text.is_empty() || area.w <= 2 || area.h <= 2 {
                return 0;
            }
            let Some(mask) = (unsafe { DibSurface::new(area.w, area.h) }) else {
                return 0;
            };
            unsafe {
                let old_font = SelectObject(mask.dc, font);
                SetBkMode(mask.dc, TRANSPARENT as i32);
                SetTextColor(mask.dc, 0x00FF_FFFF);
                let wtext = wide(text);
                let mut sz = SIZE::default();
                GetTextExtentPoint32W(mask.dc, wtext.as_ptr(), (wtext.len() - 1) as i32, &mut sz);
                let mut rc = RECT {
                    left: 0,
                    top: 0,
                    right: area.w,
                    bottom: area.h,
                };
                DrawTextW(
                    mask.dc,
                    wtext.as_ptr(),
                    -1,
                    &mut rc,
                    align_flags | DT_SINGLELINE | DT_NOPREFIX | DT_END_ELLIPSIS,
                );
                SelectObject(mask.dc, old_font);

                let src = mask.pixels();
                for my in 0..area.h {
                    let dy = area.y + my;
                    if dy < 0 || dy >= self.h {
                        continue;
                    }
                    for mx in 0..area.w {
                        let dx = area.x + mx;
                        if dx < 0 || dx >= self.w {
                            continue;
                        }
                        let si = ((my * area.w + mx) * 4) as usize;
                        let cov_u8 = src[si].max(src[si + 1]).max(src[si + 2]);
                        if cov_u8 > 2 {
                            let cov = (cov_u8 as f32 / 255.).powf(0.88);
                            self.blend_px(dx, dy, rgb[0], rgb[1], rgb[2], cov);
                        }
                    }
                }
                sz.cx.min(area.w)
            }
        }
    }

    impl Drop for DibSurface {
        fn drop(&mut self) {
            unsafe {
                SelectObject(self.dc, self.old);
                DeleteObject(self.bmp);
                DeleteDC(self.dc);
            }
        }
    }

    #[inline]
    fn sd_round_rect(px: f32, py: f32, cx: f32, cy: f32, hx: f32, hy: f32, r: f32) -> f32 {
        let qx = (px - cx).abs() - (hx - r);
        let qy = (py - cy).abs() - (hy - r);
        qx.max(0.).hypot(qy.max(0.)) + qx.max(qy).min(0.) - r
    }

    unsafe fn make_font(name: &str, px: i32, weight: i32) -> HFONT {
        unsafe {
            CreateFontW(
                -px.max(8),
                0,
                0,
                0,
                weight,
                0,
                0,
                0,
                DEFAULT_CHARSET as u32,
                0,
                0,
                ANTIALIASED_QUALITY as u32,
                0,
                wide(name).as_ptr(),
            )
        }
    }

    unsafe fn measure_text(font: HFONT, text: &str) -> i32 {
        unsafe {
            let dc = CreateCompatibleDC(null_mut());
            if dc.is_null() {
                return 0;
            }
            let old = SelectObject(dc, font);
            let wtext = wide(text);
            let mut sz = SIZE::default();
            GetTextExtentPoint32W(dc, wtext.as_ptr(), (wtext.len() - 1) as i32, &mut sz);
            SelectObject(dc, old);
            DeleteDC(dc);
            sz.cx
        }
    }

    /// Ensure accent color stays clearly legible against light surfaces (taskbar/light glass).
    fn adapt_accent(c: [u8; 3], on_light: bool) -> [u8; 3] {
        if !on_light {
            return c;
        }
        [
            (c[0] as f32 * 0.72) as u8,
            (c[1] as f32 * 0.72) as u8,
            (c[2] as f32 * 0.85) as u8,
        ]
    }

    unsafe fn commit_layered(hwnd: HWND, surface: &DibSurface, pos: Option<POINT>) {
        unsafe {
            let blend = BLENDFUNCTION {
                BlendOp: AC_SRC_OVER as u8,
                BlendFlags: 0,
                SourceConstantAlpha: 255,
                AlphaFormat: AC_SRC_ALPHA as u8,
            };
            let size = SIZE {
                cx: surface.w,
                cy: surface.h,
            };
            let src_pt = POINT { x: 0, y: 0 };
            let dst_ptr = pos.as_ref().map_or(std::ptr::null(), |p| p as *const POINT);
            UpdateLayeredWindow(
                hwnd,
                null_mut(),
                dst_ptr,
                &size,
                surface.dc,
                &src_pt,
                0,
                &blend,
                ULW_ALPHA,
            );
        }
    }

    fn paint_sparkline(
        surface: &mut DibSurface,
        rect: RectF,
        scale: f32,
        samples: &[Flow],
        colors: [[u8; 3]; 2],
        light: bool,
    ) {
        let w = (rect.right - rect.left).max(1.);
        let h = (rect.bottom - rect.top).max(1.);
        let base_c = if light { [15, 23, 42] } else { [255, 255, 255] };
        surface.draw_aa_segment(
            (rect.left, rect.bottom - 0.5),
            (rect.right, rect.bottom - 0.5),
            1.0,
            base_c,
            if light { 0.08 } else { 0.07 },
        );
        if samples.is_empty() {
            return;
        }
        let peak = samples.iter().map(|f| f.down.max(f.up)).max().unwrap_or(0);
        let max_v = (peak as f32 * 1.15).max(1024.);
        let count = samples.len();
        let slots = count.max(2);
        let x_of = |i: usize| -> f32 {
            if count == 1 {
                rect.right - 2. * scale
            } else {
                rect.left + (i as f32 / (slots - 1) as f32) * (w - 2. * scale)
            }
        };
        let y_of = |v: u64| -> f32 {
            let norm = (v as f32 / max_v).clamp(0., 1.);
            (rect.bottom - 1.5 * scale) - norm * (h - 4. * scale)
        };

        for (is_up, raw_color, fill_top) in [
            (false, colors[0], if light { 0.22 } else { 0.30 }),
            (true, colors[1], if light { 0.16 } else { 0.22 }),
        ] {
            let color = adapt_accent(raw_color, light);
            let pts: Vec<(f32, f32)> = samples
                .iter()
                .enumerate()
                .map(|(i, f)| (x_of(i), y_of(if is_up { f.up } else { f.down })))
                .collect();

            if pts.len() >= 2 {
                let x_start = pts[0].0.floor().max(rect.left) as i32;
                let x_end = pts[pts.len() - 1].0.ceil().min(rect.right) as i32;
                let bot_i = rect.bottom.floor() as i32;
                for x in x_start..=x_end {
                    let xf = x as f32 + 0.5;
                    let idx = pts.partition_point(|p| p.0 < xf);
                    let y_curve = if idx == 0 {
                        pts[0].1
                    } else if idx >= pts.len() {
                        pts[pts.len() - 1].1
                    } else {
                        let (x0, y0) = pts[idx - 1];
                        let (x1, y1) = pts[idx];
                        let t = ((xf - x0) / (x1 - x0).max(1e-4)).clamp(0., 1.);
                        y0 + (y1 - y0) * t
                    };
                    let y_top_i = y_curve.floor().max(rect.top) as i32;
                    let span = (rect.bottom - y_curve).max(1.);
                    for y in y_top_i..bot_i {
                        let frac = ((y as f32 - y_curve) / span).clamp(0., 1.);
                        let a = fill_top * (1. - frac).powf(1.55);
                        if a > 0.004 {
                            surface.blend_px(x, y, color[0], color[1], color[2], a);
                        }
                    }
                }
                for pair in pts.windows(2) {
                    surface.draw_aa_segment(pair[0], pair[1], (1.65 * scale).max(1.4), color, 0.96);
                }
            }
            if let Some(&(lx, ly)) = pts.last() {
                surface.draw_aa_circle(lx, ly, 4.2 * scale, color, 0.24);
                surface.draw_aa_circle(lx, ly, 2.1 * scale, color, 1.0);
            }
        }
    }

    unsafe fn paint_metric_row(
        surface: &mut DibSurface,
        row: &MetricRow,
        cell: TextBox,
        scale: f32,
        fonts: RowFonts,
    ) {
        let mut cx = cell.x;
        let cy = cell.y as f32 + cell.h as f32 * 0.5;
        let accent = adapt_accent(row.accent, fonts.on_light);

        if !row.tag.is_empty() {
            let tw = unsafe {
                surface.draw_text_opaque(
                    row.tag,
                    fonts.tag,
                    TextBox {
                        x: cx,
                        y: cell.y,
                        w: (22. * scale) as i32,
                        h: cell.h,
                    },
                    fonts.unit_rgb,
                    DT_LEFT | DT_VCENTER,
                )
            };
            cx += tw + (2. * scale) as i32;
        }
        if let Some(up) = row.arrow {
            let arrow_w = (12. * scale).round() as i32;
            surface.draw_arrow(cx as f32 + arrow_w as f32 * 0.45, cy, up, scale, accent);
            cx += arrow_w + (3. * scale) as i32;
        } else {
            let dot_w = (10. * scale).round() as i32;
            surface.draw_aa_circle(cx as f32 + 3.5 * scale, cy, 2.6 * scale, accent, 0.95);
            cx += dot_w;
        }

        let rem_w = (cell.x + cell.w - cx).max(16);
        let num_w = unsafe {
            surface.draw_text_opaque(
                &row.num,
                fonts.num,
                TextBox {
                    x: cx,
                    y: cell.y,
                    w: rem_w,
                    h: cell.h,
                },
                fonts.num_rgb,
                DT_LEFT | DT_VCENTER,
            )
        };
        if !row.unit.is_empty() {
            let gap = (3.5 * scale).round() as i32;
            let unit_x = cx + num_w + gap;
            let unit_rem = (cell.x + cell.w - unit_x).max(0);
            if unit_rem > 6 {
                let nudge = (1.6 * scale).round() as i32;
                unsafe {
                    surface.draw_text_opaque(
                        &row.unit,
                        fonts.unit,
                        TextBox {
                            x: unit_x,
                            y: cell.y + nudge,
                            w: unit_rem,
                            h: cell.h - nudge,
                        },
                        fonts.unit_rgb,
                        DT_LEFT | DT_VCENTER,
                    );
                }
            }
        }
    }

    /// Build the floating glass pill DIB surface (shared by live Win32 commits and visual tests).
    unsafe fn build_floating_surface(
        d: &Display,
        scale: f32,
        light: bool,
        hovered: bool,
    ) -> Option<DibSurface> {
        let w = &d.config.float;
        let rows = build_rows(d, w);
        let has_spark = w.items[0..4].iter().any(|v| *v);

        let num_px = ((w.size as f32) * scale).round() as i32;
        let unit_px = ((w.size as f32 * 0.78).max(10.) * scale).round() as i32;
        let tag_px = ((w.size as f32 * 0.76).max(10.) * scale).round() as i32;

        let num_font = unsafe { make_font(&w.font, num_px, 600) };
        let unit_font = unsafe { make_font(&w.font, unit_px, 500) };
        let tag_font = unsafe { make_font(&w.font, tag_px, 500) };

        let both_scopes = (w.items[0] || w.items[1]) && (w.items[2] || w.items[3]);
        let tmpl_num = unsafe { measure_text(num_font, "999.99") };
        let tmpl_unit = unsafe { measure_text(unit_font, "MB/s") };
        let tmpl_tag = if both_scopes || w.items[4..].iter().any(|v| *v) {
            unsafe { measure_text(tag_font, "代") + (3. * scale) as i32 }
        } else {
            0
        };
        let arrow_slot = (15. * scale).round() as i32;
        let metric_w = tmpl_tag + arrow_slot + tmpl_num + (4. * scale) as i32 + tmpl_unit;

        let pad_x = (14. * scale).round() as i32;
        let pad_y = (10. * scale).round() as i32;
        let row_h = ((num_px as f32 * 1.48).max(20. * scale)).round() as i32;
        let row_gap = (2. * scale).round() as i32;
        let n_rows = rows.len().max(1) as i32;
        let spark_w = if has_spark {
            (86. * scale).round() as i32
        } else {
            0
        };
        let sep_gap = if has_spark {
            (20. * scale).round() as i32
        } else {
            0
        };

        let card_w = pad_x + metric_w + sep_gap + spark_w + pad_x;
        let card_h = pad_y * 2 + n_rows * row_h + (n_rows - 1) * row_gap;
        let shadow_pad = (SHADOW_PAD_DIP * scale).round() as i32;
        let total_w = card_w + shadow_pad * 2;
        let total_h = card_h + shadow_pad * 2;

        let mut surface = unsafe { DibSurface::new(total_w, total_h) };
        if let Some(ref mut surface) = surface {
            let panel = if light {
                PanelStyle {
                    radius: 11.5 * scale,
                    top_rgb: [255, 255, 255],
                    bot_rgb: [242, 246, 253],
                    fill_alpha: 0.94,
                    border_rgb: [15, 23, 42],
                    border_top_a: if hovered { 0.22 } else { 0.13 },
                    border_bot_a: if hovered { 0.18 } else { 0.10 },
                    shadow: Some((2.5 * scale, 5.5 * scale, 0.16)),
                }
            } else {
                PanelStyle {
                    radius: 11.5 * scale,
                    top_rgb: [27, 35, 51],
                    bot_rgb: [19, 25, 38],
                    fill_alpha: 0.92,
                    border_rgb: [255, 255, 255],
                    border_top_a: if hovered { 0.28 } else { 0.17 },
                    border_bot_a: if hovered { 0.14 } else { 0.08 },
                    shadow: Some((2.5 * scale, 5.5 * scale, 0.36)),
                }
            };
            surface.fill_round_rect_panel(
                RectF {
                    left: shadow_pad as f32,
                    top: shadow_pad as f32,
                    right: (shadow_pad + card_w) as f32,
                    bottom: (shadow_pad + card_h) as f32,
                },
                panel,
            );

            let row_fonts = RowFonts {
                num: num_font,
                unit: unit_font,
                tag: tag_font,
                num_rgb: if light { [16, 24, 43] } else { [244, 247, 254] },
                unit_rgb: if light {
                    [92, 107, 136]
                } else {
                    [152, 167, 194]
                },
                on_light: light,
            };
            for (i, row) in rows.iter().enumerate() {
                let ry = shadow_pad + pad_y + i as i32 * (row_h + row_gap);
                unsafe {
                    paint_metric_row(
                        surface,
                        row,
                        TextBox {
                            x: shadow_pad + pad_x,
                            y: ry,
                            w: metric_w,
                            h: row_h,
                        },
                        scale,
                        row_fonts,
                    );
                }
            }

            if has_spark {
                let sep_x = (shadow_pad + pad_x + metric_w) as f32 + sep_gap as f32 * 0.45;
                surface.draw_aa_segment(
                    (sep_x, (shadow_pad + pad_y + (2. * scale) as i32) as f32),
                    (
                        sep_x,
                        (shadow_pad + card_h - pad_y - (2. * scale) as i32) as f32,
                    ),
                    1.0,
                    if light { [15, 23, 42] } else { [255, 255, 255] },
                    if light { 0.09 } else { 0.08 },
                );
                paint_sparkline(
                    surface,
                    RectF {
                        left: (shadow_pad + pad_x + metric_w + sep_gap) as f32,
                        top: (shadow_pad + pad_y) as f32,
                        right: (shadow_pad + card_w - pad_x + (2. * scale) as i32) as f32,
                        bottom: (shadow_pad + card_h - pad_y) as f32,
                    },
                    scale,
                    &d.sparkline,
                    w.colors,
                    light,
                );
            }
        }

        unsafe {
            DeleteObject(num_font);
            DeleteObject(unit_font);
            DeleteObject(tag_font);
        }
        surface
    }

    /// Measure and render the floating glass pill via UpdateLayeredWindow.
    unsafe fn render_floating(s: &State, move_to: Option<POINT>) -> (i32, i32) {
        let hwnd = s.floating;
        let scale = unsafe { GetDpiForWindow(hwnd) }.max(96) as f32 / 96.;
        let light = floating_is_light(&s.display.config, s.system_light_apps);
        if let Some(surface) =
            unsafe { build_floating_surface(&s.display, scale, light, s.hover_float) }
        {
            let dims = (surface.w, surface.h);
            unsafe { commit_layered(hwnd, &surface, move_to) };
            return dims;
        }
        (1, 1)
    }

    enum BarPlacement {
        Visible(i32, i32, i32, i32, f32), // x, y, w, h, scale
        Hidden,                           // auto-hidden taskbar or fullscreen app
        Unavailable,                      // insufficient space or unsupported taskbar
    }

    unsafe fn is_fullscreen_on_monitor(shell_tray: HWND, mon: RECT) -> bool {
        unsafe {
            let mut state = 0;
            if SHQueryUserNotificationState(&mut state) == 0
                && state == QUNS_RUNNING_D3D_FULL_SCREEN
            {
                return true;
            }
            let fg = GetForegroundWindow();
            if fg.is_null() || fg == shell_tray || IsWindowVisible(fg) == 0 {
                return false;
            }
            let mut cls = [0u16; 64];
            let len = GetClassNameW(fg, cls.as_mut_ptr(), cls.len() as i32);
            if len > 0 {
                let name = String::from_utf16_lossy(&cls[..len as usize]);
                if matches!(
                    name.as_str(),
                    "Progman" | "WorkerW" | "Shell_TrayWnd" | "XamlExplorerHostIslandWindow"
                ) {
                    return false;
                }
            }
            let mut fg_rect = RECT::default();
            if GetWindowRect(fg, &mut fg_rect) == 0 {
                return false;
            }
            fg_rect.left <= mon.left
                && fg_rect.top <= mon.top
                && fg_rect.right >= mon.right
                && fg_rect.bottom >= mon.bottom
        }
    }

    unsafe fn measure_taskbar_width(w: &Widget, scale: f32) -> i32 {
        let num_px = ((w.size as f32) * scale).round() as i32;
        let unit_px = ((w.size as f32 * 0.78).max(9.) * scale).round() as i32;
        let tag_px = ((w.size as f32 * 0.76).max(9.) * scale).round() as i32;
        let num_font = unsafe { make_font(&w.font, num_px, 600) };
        let unit_font = unsafe { make_font(&w.font, unit_px, 500) };
        let tag_font = unsafe { make_font(&w.font, tag_px, 500) };
        let both_scopes = (w.items[0] || w.items[1]) && (w.items[2] || w.items[3]);
        let tmpl_num = unsafe { measure_text(num_font, "999.9") };
        let tmpl_unit = unsafe { measure_text(unit_font, "MB/s") };
        let tmpl_tag = if both_scopes || w.items[4..].iter().any(|v| *v) {
            unsafe { measure_text(tag_font, "代") + (2. * scale) as i32 }
        } else {
            0
        };
        unsafe {
            DeleteObject(num_font);
            DeleteObject(unit_font);
            DeleteObject(tag_font);
        }
        let col_w = tmpl_tag + (14. * scale) as i32 + tmpl_num + (4. * scale) as i32 + tmpl_unit;
        let cols = w.items.iter().filter(|v| **v).count().div_ceil(2).max(1) as i32;
        let pad_x = (10. * scale).round() as i32;
        let col_gap = (10. * scale).round() as i32;
        pad_x * 2 + cols * col_w + (cols - 1) * col_gap
    }

    /// Compute docked overlay geometry over Win11/Win10 taskbar without cross-process WS_CHILD injection.
    unsafe fn compute_bar_placement(w: &Widget) -> BarPlacement {
        unsafe {
            let shell = FindWindowW(wide("Shell_TrayWnd").as_ptr(), null_mut());
            if shell.is_null() {
                return BarPlacement::Unavailable;
            }
            if IsWindowVisible(shell) == 0 {
                return BarPlacement::Hidden;
            }
            let mut bar_r = RECT::default();
            if GetWindowRect(shell, &mut bar_r) == 0 {
                return BarPlacement::Unavailable;
            }
            let mon = MonitorFromWindow(shell, MONITOR_DEFAULTTONEAREST);
            let mut mi = MONITORINFO {
                cbSize: size_of::<MONITORINFO>() as u32,
                ..Default::default()
            };
            if !mon.is_null() && GetMonitorInfoW(mon, &mut mi) != 0 {
                let mr = mi.rcMonitor;
                // Auto-hidden taskbar collapsed offscreen or fullscreen app active.
                if bar_r.top >= mr.bottom - 4
                    || bar_r.bottom <= mr.top + 4
                    || is_fullscreen_on_monitor(shell, mr)
                {
                    return BarPlacement::Hidden;
                }
            }
            let bar_w = bar_r.right - bar_r.left;
            let bar_h = bar_r.bottom - bar_r.top;
            if bar_w <= bar_h || !(24..=160).contains(&bar_h) {
                return BarPlacement::Unavailable;
            }
            let notify = FindWindowExW(
                shell,
                null_mut(),
                wide("TrayNotifyWnd").as_ptr(),
                null_mut(),
            );
            let mut notify_r = RECT::default();
            if notify.is_null() || GetWindowRect(notify, &mut notify_r) == 0 {
                return BarPlacement::Unavailable;
            }
            let scale = GetDpiForWindow(shell).max(96) as f32 / 96.;
            let width = measure_taskbar_width(w, scale);
            let x = notify_r.left - width - (6. * scale).round() as i32;

            // Avoid colliding with taskbar app buttons (ReBarWindow32).
            let mut safe_left = bar_r.left + bar_w / 2;
            let rebar = FindWindowExW(
                shell,
                null_mut(),
                wide("ReBarWindow32").as_ptr(),
                null_mut(),
            );
            let mut rebar_r = RECT::default();
            if !rebar.is_null() && GetWindowRect(rebar, &mut rebar_r) != 0 && rebar_r.right > 0 {
                safe_left = rebar_r.right + (8. * scale).round() as i32;
            }
            if x < safe_left || x < bar_r.left + 8 {
                return BarPlacement::Unavailable;
            }
            BarPlacement::Visible(x, bar_r.top, width, bar_h, scale)
        }
    }

    /// Returns true if `other` sits above `hwnd` in the Win32 Z-order.
    unsafe fn is_behind(hwnd: HWND, other: HWND) -> bool {
        let mut cur = unsafe { GetWindow(hwnd, GW_HWNDPREV) };
        for _ in 0..48 {
            if cur.is_null() {
                return false;
            }
            if cur == other {
                return true;
            }
            cur = unsafe { GetWindow(cur, GW_HWNDPREV) };
        }
        false
    }

    unsafe fn render_taskbar(s: &State, x: i32, y: i32, width: i32, height: i32, scale: f32) {
        let w = &s.display.config.bar;
        let rows = build_rows(&s.display, w);
        let light = s.system_light_taskbar;

        let per_col = rows.len().clamp(1, 2);
        let cols = rows.len().div_ceil(per_col).max(1) as i32;
        let pad_x = (10. * scale).round() as i32;
        let col_gap = (10. * scale).round() as i32;
        let col_w = ((width - pad_x * 2 - (cols - 1) * col_gap) / cols).max(40);
        let pad_y = ((height as f32 * 0.10).max(3. * scale)).round() as i32;
        let row_h = ((height - pad_y * 2) / per_col as i32).max(12);

        let num_px = (((w.size as f32) * scale).round() as i32).min(row_h - 1);
        let unit_px = ((num_px as f32 * 0.78).max(9.)).round() as i32;
        let tag_px = ((num_px as f32 * 0.76).max(9.)).round() as i32;
        let num_font = unsafe { make_font(&w.font, num_px, 600) };
        let unit_font = unsafe { make_font(&w.font, unit_px, 500) };
        let tag_font = unsafe { make_font(&w.font, tag_px, 500) };

        if let Some(mut surface) = unsafe { DibSurface::new(width, height) } {
            // Paint alpha=1 across the slot so Win32 hit-testing (hover/click) never falls
            // through transparent gaps between glyphs while remaining invisible on the taskbar.
            for px in surface.pixels_mut().chunks_exact_mut(4) {
                px[3] = 1;
            }
            if s.hover_bar {
                let inset_y = (4. * scale).round();
                let inset_x = (2. * scale).round();
                let (bg, rim, a, ra) = if light {
                    ([15, 23, 42], [15, 23, 42], 0.06, 0.09)
                } else {
                    ([255, 255, 255], [255, 255, 255], 0.09, 0.12)
                };
                surface.fill_round_rect_panel(
                    RectF {
                        left: inset_x,
                        top: inset_y,
                        right: width as f32 - inset_x,
                        bottom: height as f32 - inset_y,
                    },
                    PanelStyle {
                        radius: 6. * scale,
                        top_rgb: bg,
                        bot_rgb: bg,
                        fill_alpha: a,
                        border_rgb: rim,
                        border_top_a: ra,
                        border_bot_a: ra,
                        shadow: None,
                    },
                );
            }
            let row_fonts = RowFonts {
                num: num_font,
                unit: unit_font,
                tag: tag_font,
                num_rgb: if light { [15, 23, 42] } else { [248, 250, 252] },
                unit_rgb: if light {
                    [71, 85, 105]
                } else {
                    [186, 198, 218]
                },
                on_light: light,
            };

            for (i, row) in rows.iter().enumerate() {
                let col = (i / per_col) as i32;
                let r_idx = (i % per_col) as i32;
                let cx = pad_x + col * (col_w + col_gap);
                let cy = pad_y + r_idx * row_h;
                unsafe {
                    paint_metric_row(
                        &mut surface,
                        row,
                        TextBox {
                            x: cx,
                            y: cy,
                            w: col_w,
                            h: row_h,
                        },
                        scale,
                        row_fonts,
                    );
                }
            }
            unsafe { commit_layered(s.bar, &surface, Some(POINT { x, y })) };
        }

        unsafe {
            DeleteObject(num_font);
            DeleteObject(unit_font);
            DeleteObject(tag_font);
        }
    }

    unsafe fn clamp_to_work_area(x: i32, y: i32, w: i32, h: i32) -> (i32, i32) {
        let mut wa = RECT::default();
        unsafe {
            let vx = GetSystemMetrics(SM_XVIRTUALSCREEN);
            let vy = GetSystemMetrics(SM_YVIRTUALSCREEN);
            let vw = GetSystemMetrics(SM_CXVIRTUALSCREEN);
            let vh = GetSystemMetrics(SM_CYVIRTUALSCREEN);
            if vw > 0 && vh > 0 {
                return (
                    x.clamp(vx, (vx + vw - w).max(vx)),
                    y.clamp(vy, (vy + vh - h).max(vy)),
                );
            }
            if SystemParametersInfoW(SPI_GETWORKAREA, 0, (&mut wa as *mut RECT).cast(), 0) != 0 {
                return (
                    x.clamp(wa.left, (wa.right - w).max(wa.left)),
                    y.clamp(wa.top, (wa.bottom - h).max(wa.top)),
                );
            }
        }
        (x, y)
    }

    unsafe fn default_float_pos(w: i32, h: i32, scale: f32) -> (i32, i32) {
        let mut wa = RECT::default();
        let margin = (24. * scale).round() as i32;
        if unsafe { SystemParametersInfoW(SPI_GETWORKAREA, 0, (&mut wa as *mut RECT).cast(), 0) }
            != 0
        {
            return (
                (wa.right - w - margin).max(wa.left),
                (wa.top + margin).min((wa.bottom - h).max(wa.top)),
            );
        }
        let sw = unsafe { GetSystemMetrics(SM_CXSCREEN) };
        ((sw - w - margin).max(0), margin)
    }

    unsafe fn repaint_hwnd(h: HWND) {
        STATE.with_borrow(|state| {
            if let Some(s) = state {
                if h == s.floating && s.display.config.floating {
                    unsafe {
                        render_floating(s, None);
                    }
                } else if h == s.bar
                    && s.display.config.taskbar
                    && let BarPlacement::Visible(x, y, w, bh, scale) =
                        unsafe { compute_bar_placement(&s.display.config.bar) }
                {
                    unsafe { render_taskbar(s, x, y, w, bh, scale) };
                }
            }
        });
    }

    unsafe extern "system" fn procedure(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
        unsafe {
            if msg != 0 && TRAY_MESSAGE.with(|m| msg == *m) {
                RESTART.set(true);
                return 0;
            }
            if msg == WM_SETTINGCHANGE {
                THEME_DIRTY.set(true);
                return 0;
            }
            if msg == WM_DISPLAYCHANGE_MSG {
                DISPLAY_DIRTY.set(true);
                return 0;
            }
            if msg == WM_DPICHANGED {
                if lp != 0 {
                    let rc = &*(lp as *const RECT);
                    SetWindowPos(
                        h,
                        null_mut(),
                        rc.left,
                        rc.top,
                        rc.right - rc.left,
                        rc.bottom - rc.top,
                        SWP_NOZORDER | SWP_NOACTIVATE,
                    );
                }
                repaint_hwnd(h);
                return 0;
            }
            let event = if msg == NOTIFY { lp as u32 } else { msg };
            match event {
                WM_ERASEBKGND => 1,
                WM_MOUSEMOVE if msg != NOTIFY => {
                    let mut need_paint = false;
                    STATE.with_borrow_mut(|s| {
                        if let Some(s) = s {
                            if h == s.floating && !s.hover_float {
                                s.hover_float = true;
                                need_paint = true;
                            } else if h == s.bar && !s.hover_bar {
                                s.hover_bar = true;
                                need_paint = true;
                            }
                        }
                    });
                    if need_paint {
                        let mut tme = TRACKMOUSEEVENT {
                            cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                            dwFlags: TME_LEAVE,
                            hwndTrack: h,
                            dwHoverTime: 0,
                        };
                        TrackMouseEvent(&mut tme);
                        repaint_hwnd(h);
                    }
                    0
                }
                WM_MOUSELEAVE_MSG => {
                    let mut need_paint = false;
                    STATE.with_borrow_mut(|s| {
                        if let Some(s) = s {
                            if h == s.floating && s.hover_float {
                                s.hover_float = false;
                                need_paint = true;
                            } else if h == s.bar && s.hover_bar {
                                s.hover_bar = false;
                                need_paint = true;
                            }
                        }
                    });
                    if need_paint {
                        repaint_hwnd(h);
                    }
                    0
                }
                WM_LBUTTONUP if msg == NOTIFY => {
                    emit(Action::Show);
                    0
                }
                WM_LBUTTONDBLCLK | WM_NCLBUTTONDBLCLK => {
                    emit(Action::Show);
                    0
                }
                WM_LBUTTONDOWN if msg != NOTIFY => {
                    let action = STATE.with_borrow(|s| {
                        s.as_ref().map(|s| {
                            if h == s.floating {
                                if s.display.config.float_locked { 0 } else { 1 }
                            } else {
                                2
                            }
                        })
                    });
                    match action {
                        Some(1) => {
                            ReleaseCapture();
                            SendMessageW(h, WM_NCLBUTTONDOWN, HTCAPTION as usize, 0);
                        }
                        Some(2) => emit(Action::Show),
                        _ => {}
                    }
                    0
                }
                WM_EXITSIZEMOVE => {
                    let mut saved = None;
                    STATE.with_borrow_mut(|s| {
                        if let Some(s) = s
                            && h == s.floating
                        {
                            let mut r = RECT::default();
                            if GetWindowRect(h, &mut r) != 0 {
                                let (cx, cy) = clamp_to_work_area(
                                    r.left,
                                    r.top,
                                    r.right - r.left,
                                    r.bottom - r.top,
                                );
                                if cx != r.left || cy != r.top {
                                    SetWindowPos(
                                        h,
                                        null_mut(),
                                        cx,
                                        cy,
                                        0,
                                        0,
                                        SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
                                    );
                                }
                                s.float_pos = Some((cx, cy));
                                saved = Some((cx, cy));
                            }
                        }
                    });
                    if let Some((x, y)) = saved {
                        emit(Action::FloatPos(x, y));
                    }
                    0
                }
                WM_RBUTTONUP => {
                    let (bar, float, locked) = STATE.with_borrow(|s| {
                        s.as_ref()
                            .map(|s| {
                                (
                                    s.display.config.taskbar,
                                    s.display.config.floating,
                                    s.display.config.float_locked,
                                )
                            })
                            .unwrap_or_default()
                    });
                    let mut pt = POINT::default();
                    GetCursorPos(&mut pt);
                    let menu = CreatePopupMenu();
                    for (id, label, on) in [
                        (1, "打开 ClashFlux", false),
                        (2, "任务栏网速", bar),
                        (3, "桌面悬浮窗", float),
                    ] {
                        AppendMenuW(
                            menu,
                            if on { MF_CHECKED } else { MF_STRING },
                            id,
                            wide(label).as_ptr(),
                        );
                    }
                    if float {
                        AppendMenuW(menu, MF_SEPARATOR, 0, null_mut());
                        AppendMenuW(
                            menu,
                            if locked { MF_CHECKED } else { MF_STRING },
                            5,
                            wide("锁定悬浮窗位置").as_ptr(),
                        );
                        AppendMenuW(menu, MF_STRING, 6, wide("重置悬浮窗位置").as_ptr());
                    }
                    AppendMenuW(menu, MF_SEPARATOR, 0, null_mut());
                    AppendMenuW(menu, MF_STRING, 4, wide("退出监测").as_ptr());
                    SetForegroundWindow(h);
                    let selection = TrackPopupMenu(
                        menu,
                        TPM_RETURNCMD | TPM_RIGHTBUTTON,
                        pt.x,
                        pt.y,
                        0,
                        h,
                        null_mut(),
                    );
                    DestroyMenu(menu);
                    match selection {
                        1 => emit(Action::Show),
                        2 => emit(Action::Bar(!bar)),
                        3 => emit(Action::Float(!float)),
                        4 => emit(Action::Quit),
                        5 => emit(Action::FloatLock(!locked)),
                        6 => emit(Action::FloatReset),
                        _ => {}
                    }
                    0
                }
                WM_CLOSE => 0,
                _ => DefWindowProcW(h, msg, wp, lp),
            }
        }
    }

    fn field<const N: usize>(dst: &mut [u16; N], s: &str) {
        dst.fill(0);
        for (cell, c) in dst.iter_mut().take(N - 1).zip(s.encode_utf16()) {
            *cell = c;
        }
    }

    unsafe fn layered_popup(class: &[u16], title: &str) -> HWND {
        unsafe {
            CreateWindowExW(
                WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_LAYERED,
                class.as_ptr(),
                wide(title).as_ptr(),
                WS_POPUP,
                0,
                0,
                1,
                1,
                null_mut(),
                null_mut(),
                GetModuleHandleW(null_mut()),
                null_mut(),
            )
        }
    }

    pub fn run(
        ctx: Wake,
        rx: mpsc::Receiver<Option<Display>>,
        tx: mpsc::Sender<Action>,
        signal: isize,
    ) {
        unsafe {
            SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
            let class = wide("ClashFluxWidgets");
            let wc = WNDCLASSW {
                lpfnWndProc: Some(procedure),
                style: CS_DBLCLKS,
                hInstance: GetModuleHandleW(null_mut()),
                hCursor: LoadCursorW(null_mut(), IDC_ARROW),
                lpszClassName: class.as_ptr(),
                ..Default::default()
            };
            RegisterClassW(&wc);
            let owner = layered_popup(&class, "ClashFlux 通知");
            let floating = layered_popup(&class, "ClashFlux 悬浮窗");
            let bar = layered_popup(&class, "ClashFlux 任务栏网速");

            let mut icon = logo(32);
            for p in icon.chunks_exact_mut(4) {
                p.swap(0, 2);
            }
            let mut ni = NOTIFYICONDATAW {
                cbSize: size_of::<NOTIFYICONDATAW>() as u32,
                hWnd: owner,
                uID: 1,
                uFlags: NIF_ICON | NIF_MESSAGE | NIF_TIP,
                uCallbackMessage: NOTIFY,
                hIcon: CreateIcon(
                    wc.hInstance,
                    32,
                    32,
                    1,
                    32,
                    [0u8; 128].as_ptr(),
                    icon.as_ptr(),
                ),
                ..Default::default()
            };

            let (system_light_taskbar, system_light_apps) = read_system_themes();
            let mut added = false;
            let mut failed = false;
            let mut float_visible = false;
            let mut bar_visible = false;
            let mut last_bar_rect = (0, 0, 0, 0);
            let mut temp_tray_until: Option<std::time::Instant> = None;
            let mut last_tip = String::new();

            STATE.replace(Some(State {
                ctx,
                tx,
                display: Display::default(),
                floating,
                bar,
                hover_float: false,
                hover_bar: false,
                float_pos: None,
                system_light_taskbar,
                system_light_apps,
            }));

            'messages: loop {
                let taskbar_active =
                    STATE.with_borrow(|s| s.as_ref().is_some_and(|s| s.display.config.taskbar));
                let timeout = if taskbar_active {
                    250
                } else if temp_tray_until.is_some() {
                    1000
                } else {
                    u32::MAX
                };
                if signal != 0 {
                    let event = signal as HANDLE;
                    MsgWaitForMultipleObjectsEx(
                        1,
                        &event,
                        timeout,
                        QS_ALLINPUT,
                        MWMO_INPUTAVAILABLE,
                    );
                } else {
                    MsgWaitForMultipleObjectsEx(
                        0,
                        null_mut(),
                        timeout.min(500),
                        QS_ALLINPUT,
                        MWMO_INPUTAVAILABLE,
                    );
                }

                let mut m = MSG::default();
                while PeekMessageW(&mut m, null_mut(), 0, 0, PM_REMOVE) != 0 {
                    TranslateMessage(&m);
                    DispatchMessageW(&m);
                }

                if RESTART.replace(false) {
                    added = false;
                    last_tip.clear();
                }
                let mut theme_changed = false;
                if THEME_DIRTY.replace(false) {
                    let (lt, la) = read_system_themes();
                    STATE.with_borrow_mut(|s| {
                        if let Some(s) = s
                            && (s.system_light_taskbar != lt || s.system_light_apps != la)
                        {
                            s.system_light_taskbar = lt;
                            s.system_light_apps = la;
                            theme_changed = true;
                        }
                    });
                }
                let display_changed = DISPLAY_DIRTY.replace(false);
                if display_changed {
                    last_bar_rect = (0, 0, 0, 0);
                }

                let mut latest = None;
                let mut notices = Vec::new();
                while let Ok(update) = rx.try_recv() {
                    let Some(mut d) = update else {
                        break 'messages;
                    };
                    notices.append(&mut d.notices);
                    latest = Some(d);
                }

                let now_inst = std::time::Instant::now();
                if temp_tray_until.is_some_and(|until| now_inst >= until) {
                    temp_tray_until = None;
                }

                let has_new_data = latest.is_some();
                let mut reset_float_pos = false;
                if let Some(mut d) = latest {
                    d.notices = notices;
                    let tip = tray_tooltip(&d);
                    if !d.notices.is_empty() && !d.config.tray {
                        temp_tray_until = Some(now_inst + std::time::Duration::from_secs(12));
                    }
                    let want_tray = d.config.tray || temp_tray_until.is_some();
                    if want_tray {
                        if !added {
                            field(&mut ni.szTip, &tip);
                            ni.uFlags = NIF_ICON | NIF_MESSAGE | NIF_TIP;
                            added = Shell_NotifyIconW(NIM_ADD, &ni) != 0;
                            if added {
                                last_tip.clone_from(&tip);
                            }
                        } else if tip != last_tip {
                            field(&mut ni.szTip, &tip);
                            ni.uFlags = NIF_TIP;
                            Shell_NotifyIconW(NIM_MODIFY, &ni);
                            last_tip.clone_from(&tip);
                        }
                        if !d.notices.is_empty() {
                            ni.uFlags = NIF_INFO;
                            ni.dwInfoFlags = NIIF_INFO;
                            field(&mut ni.szInfoTitle, "ClashFlux 用量提醒");
                            field(&mut ni.szInfo, &d.notices.join("\n"));
                            Shell_NotifyIconW(NIM_MODIFY, &ni);
                        }
                    } else if added {
                        Shell_NotifyIconW(NIM_DELETE, &ni);
                        added = false;
                        last_tip.clear();
                    }
                    d.notices.clear();

                    STATE.with_borrow_mut(|s| {
                        let s = s.as_mut().unwrap();
                        if s.display.config.float_pos.is_some() && d.config.float_pos.is_none() {
                            s.float_pos = None;
                            reset_float_pos = true;
                        } else if s.float_pos.is_none()
                            && let Some([fx, fy]) = d.config.float_pos
                        {
                            s.float_pos = Some((fx, fy));
                        }
                        s.display = d;
                    });
                } else if added && temp_tray_until.is_none() {
                    let tray_on = STATE.with_borrow(|s| s.as_ref().unwrap().display.config.tray);
                    if !tray_on {
                        Shell_NotifyIconW(NIM_DELETE, &ni);
                        added = false;
                        last_tip.clear();
                    }
                }

                // 1. Update Taskbar Docked Overlay (on new data, theme change, or 250ms keepalive).
                let bar_enabled = STATE.with_borrow(|s| s.as_ref().unwrap().display.config.taskbar);
                if bar_enabled {
                    let placement = STATE.with_borrow(|s| {
                        compute_bar_placement(&s.as_ref().unwrap().display.config.bar)
                    });
                    match placement {
                        BarPlacement::Visible(x, y, w, h, scale) => {
                            if failed {
                                failed = false;
                                emit(Action::Problem(String::new()));
                            }
                            let geom_changed = last_bar_rect != (x, y, w, h);
                            if !bar_visible || geom_changed || has_new_data || theme_changed {
                                STATE.with_borrow(|s| {
                                    render_taskbar(s.as_ref().unwrap(), x, y, w, h, scale);
                                });
                                last_bar_rect = (x, y, w, h);
                            }
                            let shell = FindWindowW(wide("Shell_TrayWnd").as_ptr(), null_mut());
                            if !bar_visible
                                || geom_changed
                                || (!shell.is_null() && is_behind(bar, shell))
                            {
                                SetWindowPos(
                                    bar,
                                    HWND_TOPMOST,
                                    x,
                                    y,
                                    w,
                                    h,
                                    SWP_NOACTIVATE | SWP_SHOWWINDOW,
                                );
                            }
                            bar_visible = true;
                        }
                        BarPlacement::Hidden => {
                            if failed {
                                failed = false;
                                emit(Action::Problem(String::new()));
                            }
                            if bar_visible {
                                ShowWindow(bar, SW_HIDE);
                                bar_visible = false;
                            }
                        }
                        BarPlacement::Unavailable => {
                            if bar_visible {
                                ShowWindow(bar, SW_HIDE);
                                bar_visible = false;
                            }
                            if !failed {
                                failed = true;
                                emit(Action::Problem(
                                    "当前任务栏剩余空间不足或非水平布局，可改用桌面悬浮窗".into(),
                                ));
                            }
                        }
                    }
                } else {
                    if bar_visible {
                        ShowWindow(bar, SW_HIDE);
                        bar_visible = false;
                    }
                    if failed {
                        failed = false;
                        emit(Action::Problem(String::new()));
                    }
                }

                // 2. Update Floating Glass Pill.
                let float_enabled =
                    STATE.with_borrow(|s| s.as_ref().unwrap().display.config.floating);
                if float_enabled {
                    if !float_visible
                        || has_new_data
                        || theme_changed
                        || display_changed
                        || reset_float_pos
                    {
                        let mut reposition = None;
                        STATE.with_borrow_mut(|s| {
                            let s = s.as_mut().unwrap();
                            let scale = GetDpiForWindow(floating).max(96) as f32 / 96.;
                            let (fw, fh) = render_floating(s, None);
                            if !float_visible || display_changed || reset_float_pos {
                                let (px, py) = match s.float_pos {
                                    Some((sx, sy)) => clamp_to_work_area(sx, sy, fw, fh),
                                    None => default_float_pos(fw, fh, scale),
                                };
                                s.float_pos = Some((px, py));
                                reposition = Some((px, py, fw, fh));
                            }
                        });
                        if let Some((px, py, fw, fh)) = reposition {
                            SetWindowPos(
                                floating,
                                HWND_TOPMOST,
                                px,
                                py,
                                fw,
                                fh,
                                SWP_NOACTIVATE | SWP_SHOWWINDOW,
                            );
                        }
                    }
                    float_visible = true;
                } else if float_visible {
                    ShowWindow(floating, SW_HIDE);
                    float_visible = false;
                }
            }

            if added {
                Shell_NotifyIconW(NIM_DELETE, &ni);
            }
            DestroyIcon(ni.hIcon);
            for w in [bar, floating, owner] {
                if !w.is_null() {
                    DestroyWindow(w);
                }
            }
        }
    }

    #[cfg(test)]
    #[test]
    fn floating_surface_renders_crisp_dark_and_light() {
        let mut d = Display {
            config: Config::default(),
            rates: [
                None,
                Some(Flow {
                    down: 8_830_000,
                    up: 1_420_000,
                }),
                None,
            ],
            sparkline: (0..36)
                .map(|i| {
                    let t = i as f32 * 0.35;
                    Flow {
                        down: ((4.5 + t.sin() * 2.4 + (t * 0.6).cos() * 1.6) * 1_000_000.) as u64,
                        up: ((1.1 + (t * 1.2).sin() * 0.45) * 1_000_000.) as u64,
                    }
                })
                .collect(),
            ..Default::default()
        };
        d.config.floating = true;
        for (name, light, scale) in [
            ("floating-dark", false, 1.0_f32),
            ("floating-light", true, 1.0_f32),
            ("floating-dark-125", false, 1.25_f32),
        ] {
            let surf = unsafe { build_floating_surface(&d, scale, light, false) }.unwrap();
            assert!(surf.w > 180 && surf.h > 50);
            let px = surf.pixels();
            // Verify opaque text/card pixels exist and outer corners remain transparent.
            assert!(px.chunks_exact(4).any(|c| c[3] == 255));
            assert_eq!(px[3], 0);
            if let Ok(dir) = std::env::var("CLASHFLUX_WIDGET_PREVIEW_DIR") {
                let mut out = Vec::with_capacity(8 + px.len());
                out.extend_from_slice(&(surf.w as u32).to_le_bytes());
                out.extend_from_slice(&(surf.h as u32).to_le_bytes());
                out.extend_from_slice(px);
                let _ = std::fs::write(format!("{dir}/{name}.bgra"), out);
            }
        }
        // Verify real Win11/Win10 taskbar placement computation does not panic and yields sane bounds.
        if let BarPlacement::Visible(x, y, w, h, scale) =
            unsafe { compute_bar_placement(&d.config.bar) }
        {
            assert!(w >= 60 && h >= 24 && scale >= 1.0 && x >= 0 && y >= 0);
        }
    }
}
