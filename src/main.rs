#![cfg_attr(all(windows, not(test)), windows_subsystem = "windows")]
mod app;
mod charts;
mod clash;
mod desktop;
mod engine;
mod model;
mod platform;
mod store;
mod ui;

fn run() -> anyhow::Result<()> {
    #[cfg(windows)]
    unsafe {
        // Opt into Per-Monitor V2 DPI before creating any tray/floating/taskbar HWNDs
        // (especially when launched hidden before eframe initializes).
        windows_sys::Win32::UI::HiDpi::SetProcessDpiAwarenessContext(
            windows_sys::Win32::UI::HiDpi::DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
        );
    }
    let dir = std::env::current_exe()?
        .parent()
        .ok_or_else(|| anyhow::anyhow!("无法确定程序目录"))?
        .join("data");
    std::fs::create_dir_all(&dir)?;
    let lock = std::fs::File::options()
        .create(true)
        .truncate(false)
        .write(true)
        .read(true)
        .open(dir.join("instance.lock"))?;
    match lock.try_lock() {
        Ok(()) => {}
        Err(std::fs::TryLockError::WouldBlock) => {
            std::fs::write(dir.join("activate"), [])?;
            return Ok(());
        }
        Err(e) => return Err(e.into()),
    }
    let launched_at_startup = std::env::args().any(|a| a == "--startup");
    let path = dir.join("clashflux.sqlite");
    let db = store::Db::open(&path)?;
    let cfg = db.load()?;
    if cfg.autostart {
        platform::sync_autostart();
    }
    let wake = engine::Wake::new();
    let mut app = app::App::new(path, db, cfg, wake.clone(), launched_at_startup)?;
    while app.wait_for_window() {
        let size = app.saved_window_size();
        let opts = eframe::NativeOptions {
            viewport: eframe::egui::ViewportBuilder::default()
                .with_inner_size(size)
                .with_min_inner_size([834., 575.])
                .with_icon(eframe::egui::IconData {
                    rgba: desktop::logo(64),
                    width: 64,
                    height: 64,
                }),
            run_and_return: true,
            centered: true,
            ..Default::default()
        };
        eframe::run_native(
            "ClashFlux",
            opts,
            Box::new(|cc| {
                wake.attach(Some(cc.egui_ctx.clone()));
                Ok(Box::new(app.open(&cc.egui_ctx)))
            }),
        )
        .map_err(|e| anyhow::anyhow!("{}", e))?;
        wake.attach(None);
        if !app.release_window() {
            break;
        }
    }
    app.finish()
}
fn main() {
    if let Err(e) = run() {
        #[cfg(windows)]
        unsafe {
            windows_sys::Win32::UI::WindowsAndMessaging::MessageBoxW(
                std::ptr::null_mut(),
                platform::wide(&format!("启动失败\n{e}")).as_ptr(),
                platform::wide("ClashFlux").as_ptr(),
                16,
            );
        }
        #[cfg(not(windows))]
        eprintln!("{e}");
    }
}

#[cfg(test)]
mod live {
    #[test]
    #[ignore = "requires local Clash"]
    fn snapshot() {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        let ctl = crate::clash::discover("", "").unwrap();
        eprintln!("transport: {}", ctl.name());
        let mut tracker = crate::model::Tracker::default();
        let mut data = crate::model::FrameData::default();
        tracker.sample(runtime.block_on(ctl.read()).unwrap(), &mut data);
        eprintln!(
            "connections: {}, attributed: {}, adapters: {}, subscriptions: {:?}",
            data.rows.len(),
            data.rows
                .iter()
                .filter(|r| r.app != crate::model::UNKNOWN)
                .count(),
            crate::platform::adapters().len(),
            crate::clash::profiles().map(|s| s.len())
        );
    }
}
#[cfg(test)]
mod tests;
