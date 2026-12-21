use crate::engine::Wake;
use crate::model::*;
use std::sync::mpsc;
pub enum Action {
    Show,
    Quit,
    Bar(bool),
    Float(bool),
    Problem(String),
}
#[derive(Default)]
pub struct Display {
    pub tick: u64,
    pub config: Config,
    pub rates: [Option<Flow>; 3],
    pub totals: [Option<Flow>; 4],
    pub left: Option<u64>,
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
    use std::{cell::RefCell, collections::VecDeque, ptr::null_mut};
    use windows_sys::Win32::{
        Foundation::*,
        Graphics::Gdi::*,
        System::LibraryLoader::GetModuleHandleW,
        UI::{HiDpi::GetDpiForWindow, Shell::*, WindowsAndMessaging::*},
    };
    struct State {
        ctx: Wake,
        tx: mpsc::Sender<Action>,
        display: Display,
        history: VecDeque<Flow>,
        floating: HWND,
    }
    thread_local! {
        static STATE:RefCell<Option<State>>=const{RefCell::new(None)};
        static RESTART:std::cell::Cell<bool>=const{std::cell::Cell::new(false)};
        static TRAY_MESSAGE:u32=unsafe{RegisterWindowMessageW(wide("TaskbarCreated").as_ptr())};
    }
    const NOTIFY: u32 = WM_APP + 1;
    fn emit(action: Action) {
        STATE.with_borrow(|s| {
            if let Some(s) = s {
                let _ = s.tx.send(action);
                s.ctx.notify();
            }
        });
    }
    fn format_size(f: Option<u64>, unit: usize, speed: bool) -> String {
        let Some(v) = f else { return "—".into() };
        let mut text = match unit {
            1 => format!("{:.1} KB", v as f64 / 1024.),
            2 => format!("{:.2} MB", v as f64 / 1048576.),
            _ => bytes(v),
        };
        if speed {
            text.push_str("/s")
        }
        text
    }
    fn labels(d: &Display, c: &Widget) -> Vec<(String, u32)> {
        let mut rows = vec![];
        let mut names = ["↓", "↑", "全↓", "全↑", "日", "月", "余"];
        if c.items[2] || c.items[3] {
            names[0] = "代↓";
            names[1] = "代↑"
        }
        for (i, on) in c.items.iter().enumerate() {
            if !on {
                continue;
            }
            let v = match i {
                0..=3 => {
                    d.rates[usize::from(i < 2)].map(|v| if i % 2 == 0 { v.down } else { v.up })
                }
                4 => d.totals[0].map(Flow::total),
                5 => d.totals[2].map(Flow::total),
                _ => d.left,
            };
            let [r, g, b] = c.colors[i % 2];
            rows.push((
                format!(
                    "{} {}",
                    names[i],
                    format_size(v, if i < 4 { c.unit } else { 0 }, i < 4)
                ),
                u32::from_le_bytes([r, g, b, 0]),
            ))
        }
        rows
    }
    unsafe fn draw(hwnd: HWND) {
        unsafe {
            let mut ps = PAINTSTRUCT::default();
            let dc = BeginPaint(hwnd, &mut ps);
            let mut rect = RECT::default();
            GetClientRect(hwnd, &mut rect);
            let brush = CreateSolidBrush(0x002c211a);
            FillRect(dc, &rect, brush);
            DeleteObject(brush);
            SetBkMode(dc, TRANSPARENT as i32);
            STATE.with_borrow(|state| {
                if let Some(s) = state {
                    let floating = hwnd == s.floating;
                    let w = if floating {
                        &s.display.config.float
                    } else {
                        &s.display.config.bar
                    };
                    let rows = labels(&s.display, w);
                    let scale = GetDpiForWindow(hwnd) as f32 / 96.;
                    let n = if floating {
                        rows.len().max(2)
                    } else {
                        rows.len().clamp(1, 2)
                    } as i32;
                    let width = (rect.right - if floating { (78. * scale) as i32 } else { 0 })
                        / (rows.len() as i32 + n - 1).max(n).div_euclid(n);
                    let height = rect.bottom / n;
                    let size = (w.size as f32 * scale) as i32;
                    let font = CreateFontW(
                        -size.min(height - 1),
                        0,
                        0,
                        0,
                        600,
                        0,
                        0,
                        0,
                        1,
                        0,
                        0,
                        5,
                        0,
                        wide(&w.font).as_ptr(),
                    );
                    let old = SelectObject(dc, font);
                    for (i, (name, color)) in rows.iter().enumerate() {
                        let i = i as i32;
                        let x = i / n * width;
                        let y = i % n * height;
                        let mut area = RECT {
                            left: x + 6,
                            top: y,
                            right: x + width,
                            bottom: y + height,
                        };
                        SetTextColor(dc, *color);
                        DrawTextW(
                            dc,
                            wide(name).as_ptr(),
                            -1,
                            &mut area,
                            DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX | DT_END_ELLIPSIS,
                        );
                    }
                    SelectObject(dc, old);
                    DeleteObject(font);
                    if floating {
                        let max = s
                            .history
                            .iter()
                            .map(|f| f.down.max(f.up))
                            .max()
                            .unwrap_or(1)
                            .max(1) as f32;
                        for (i, [r, g, b]) in w.colors.iter().copied().enumerate() {
                            let pen = CreatePen(PS_SOLID, 2, u32::from_le_bytes([r, g, b, 0]));
                            let prev = SelectObject(dc, pen);
                            for (j, f) in s.history.iter().enumerate() {
                                let x = rect.right
                                    - 8
                                    - ((s.history.len() - 1 - j) as f32 * scale * 2.) as i32;
                                let v = if i == 0 { f.down } else { f.up };
                                let y = rect.bottom
                                    - 9
                                    - (v as f32 / max * (rect.bottom - 18) as f32) as i32;
                                if j == 0 {
                                    MoveToEx(dc, x, y, null_mut());
                                } else {
                                    LineTo(dc, x, y);
                                }
                            }
                            SelectObject(dc, prev);
                            DeleteObject(pen);
                        }
                    }
                }
            });
            EndPaint(hwnd, &ps);
        }
    }
    unsafe extern "system" fn procedure(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
        unsafe {
            if msg != 0 && TRAY_MESSAGE.with(|m| msg == *m) {
                RESTART.set(true);
                return 0;
            }
            let event = if msg == NOTIFY { lp as u32 } else { msg };
            match event {
                WM_PAINT => {
                    draw(h);
                    0
                }
                WM_ERASEBKGND => 1,
                WM_LBUTTONUP if msg == NOTIFY => {
                    emit(Action::Show);
                    0
                }
                WM_LBUTTONDBLCLK => {
                    emit(Action::Show);
                    0
                }
                WM_LBUTTONDOWN if msg != NOTIFY => {
                    if STATE.with_borrow(|s| s.as_ref().is_some_and(|s| h == s.floating)) {
                        windows_sys::Win32::UI::Input::KeyboardAndMouse::ReleaseCapture();
                        SendMessageW(h, WM_NCLBUTTONDOWN, HTCAPTION as usize, 0);
                    } else {
                        emit(Action::Show)
                    }
                    0
                }
                WM_RBUTTONUP => {
                    let (bar, float) = STATE.with_borrow(|s| {
                        s.as_ref()
                            .map(|s| (s.display.config.taskbar, s.display.config.floating))
                            .unwrap_or_default()
                    });
                    let mut pt = POINT::default();
                    GetCursorPos(&mut pt);
                    let menu = CreatePopupMenu();
                    for (id, label, on) in [
                        (1, "打开 ClashFlux", false),
                        (2, "任务栏网速", bar),
                        (3, "桌面悬浮窗", float),
                        (4, "退出监测", false),
                    ] {
                        AppendMenuW(
                            menu,
                            if on { MF_CHECKED } else { MF_STRING },
                            id,
                            wide(label).as_ptr(),
                        );
                    }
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
    unsafe fn window(class: &[u16], parent: HWND, title: &str) -> HWND {
        unsafe {
            let (style, ex) = if parent.is_null() {
                (WS_POPUP, WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_LAYERED)
            } else {
                (WS_CHILD, WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW)
            };
            CreateWindowExW(
                ex,
                class.as_ptr(),
                wide(title).as_ptr(),
                style,
                0,
                0,
                1,
                1,
                parent,
                null_mut(),
                GetModuleHandleW(null_mut()),
                null_mut(),
            )
        }
    }
    // Keep Explorer's controls untouched. Only position our own child in the space preceding the tray.
    unsafe fn bar_window(class: &[u16], bar: &mut HWND, w: &Widget) -> bool {
        unsafe {
            let parent = FindWindowW(wide("Shell_TrayWnd").as_ptr(), null_mut());
            if parent.is_null() {
                return false;
            }
            let tray = FindWindowExW(
                parent,
                null_mut(),
                wide("TrayNotifyWnd").as_ptr(),
                null_mut(),
            );
            let mut tray_rect = RECT::default();
            let mut bounds = RECT::default();
            if tray.is_null()
                || GetWindowRect(tray, &mut tray_rect) == 0
                || GetClientRect(parent, &mut bounds) == 0
            {
                return false;
            }
            let mut pos = POINT {
                x: tray_rect.left,
                y: tray_rect.top,
            };
            ScreenToClient(parent, &mut pos);
            let cols = w.items.iter().filter(|v| **v).count().div_ceil(2).max(1) as i32;
            let width = (w.size as i32 * 8 + 13) * cols * GetDpiForWindow(parent) as i32 / 96;
            if pos.x - width < bounds.right / 2 || bounds.bottom < 20 || bounds.bottom > 150 {
                return false;
            }
            if IsWindow(*bar) == 0 || GetParent(*bar) != parent {
                if IsWindow(*bar) != 0 {
                    DestroyWindow(*bar);
                }
                *bar = window(class, parent, "ClashFlux 网速");
            }
            if (*bar).is_null() {
                return false;
            }
            let ok = SetWindowPos(
                *bar,
                HWND_TOP,
                pos.x - width - 4,
                0,
                width,
                bounds.bottom,
                SWP_NOACTIVATE | SWP_SHOWWINDOW,
            );
            InvalidateRect(*bar, null_mut(), 0);
            ok != 0
        }
    }
    pub fn run(
        ctx: Wake,
        rx: mpsc::Receiver<Option<Display>>,
        tx: mpsc::Sender<Action>,
        signal: isize,
    ) {
        unsafe {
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
            let owner = window(&class, null_mut(), "ClashFlux 通知");
            let floating = window(&class, null_mut(), "ClashFlux 悬浮窗");
            SetLayeredWindowAttributes(floating, 0, 236, LWA_ALPHA);
            let mut icon = logo(32);
            for p in icon.chunks_exact_mut(4) {
                p.swap(0, 2)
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
            let mut added = false;
            let mut bar = null_mut();
            let mut failed = false;
            let mut visible = false;
            let mut previous_size = (0, 0);
            STATE.replace(Some(State {
                ctx,
                tx,
                display: Display::default(),
                history: VecDeque::new(),
                floating,
            }));
            'messages: loop {
                if signal != 0 {
                    let event = signal as HANDLE;
                    MsgWaitForMultipleObjectsEx(
                        1,
                        &event,
                        u32::MAX,
                        QS_ALLINPUT,
                        MWMO_INPUTAVAILABLE,
                    );
                } else {
                    MsgWaitForMultipleObjectsEx(
                        0,
                        null_mut(),
                        500,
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
                }
                let mut latest = None;
                let mut notices = Vec::new();
                while let Ok(update) = rx.try_recv() {
                    let Some(mut d) = update else { break 'messages };
                    notices.append(&mut d.notices);
                    latest = Some(d);
                }
                let Some(mut d) = latest else { continue };
                d.notices = notices;
                field(&mut ni.szTip, "ClashFlux · 点击打开，右键菜单");
                ni.uFlags = NIF_ICON | NIF_MESSAGE | NIF_TIP;
                if d.config.tray || !d.notices.is_empty() {
                    if !added {
                        added = Shell_NotifyIconW(NIM_ADD, &ni) != 0;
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
                    added = false
                }
                let enabled = d.config.taskbar;
                let ok = enabled && bar_window(&class, &mut bar, &d.config.bar);
                if !ok && !bar.is_null() {
                    ShowWindow(bar, SW_HIDE);
                }
                if failed != (enabled && !ok) {
                    failed = enabled && !ok;
                    emit(Action::Problem(if failed {
                        "任务栏空间不足或不支持嵌入，可改用悬浮窗".into()
                    } else {
                        String::new()
                    }));
                }
                if d.config.floating {
                    let scale = GetDpiForWindow(floating) as f32 / 96.;
                    let w = &d.config.float;
                    let width = ((w.size * 8 + 100) as f32 * scale) as i32;
                    let height = ((w.size + 10) as f32
                        * scale
                        * w.items.iter().filter(|v| **v).count().max(2) as f32)
                        as i32;
                    let x = GetSystemMetrics(SM_CXSCREEN) - width - 32;
                    SetWindowPos(
                        floating,
                        HWND_TOPMOST,
                        x,
                        75,
                        width,
                        height,
                        SWP_NOACTIVATE | SWP_SHOWWINDOW | if visible { SWP_NOMOVE } else { 0 },
                    );
                    if !visible || previous_size != (width, height) {
                        previous_size = (width, height);
                        let region = CreateRoundRectRgn(0, 0, width + 1, height + 1, 22, 22);
                        if SetWindowRgn(floating, region, 1) == 0 {
                            DeleteObject(region);
                        }
                    }
                    InvalidateRect(floating, null_mut(), 0);
                } else if visible {
                    ShowWindow(floating, SW_HIDE);
                }
                visible = d.config.floating;
                STATE.with_borrow_mut(|s| {
                    let s = s.as_mut().unwrap();
                    let items = d.config.float.items;
                    let scope = usize::from(items[0] || items[1] || !(items[2] || items[3]));
                    if !visible || items != s.display.config.float.items {
                        s.history.clear();
                    }
                    if visible && s.display.tick != d.tick {
                        if let Some(f) = d.rates[scope] {
                            s.history.push_back(f);
                            if s.history.len() > 33 {
                                s.history.pop_front();
                            }
                        } else {
                            s.history.clear()
                        }
                    }
                    d.notices.clear();
                    s.display = d;
                });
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
}
