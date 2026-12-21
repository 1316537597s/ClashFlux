use crate::{
    clash,
    model::*,
    platform,
    store::{self, Db},
};
use chrono::Local;
use eframe::egui;
use std::{
    collections::VecDeque,
    path::PathBuf,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::{Duration, Instant},
};

/// A hidden monitor has no graphics context. Wake the resident event loop
/// directly until the next time a window is requested.
#[derive(Clone)]
pub struct Wake {
    ui: Arc<Mutex<Option<egui::Context>>>,
    main: thread::Thread,
}
impl Wake {
    pub fn new() -> Self {
        Self {
            ui: Arc::default(),
            main: thread::current(),
        }
    }
    pub fn attach(&self, ctx: Option<egui::Context>) {
        *self.ui.lock().unwrap() = ctx;
    }
    fn resident(&self) -> bool {
        self.ui.lock().unwrap().is_none()
    }
    pub fn notify(&self) {
        let ctx = self.ui.lock().unwrap().clone();
        if let Some(ctx) = ctx {
            ctx.request_repaint()
        } else {
            self.main.unpark()
        }
    }
}

#[derive(Default)]
pub struct Live {
    pub data: FrameData,
    pub status: String,
    pub transport: String,
    pub adapter: String,
    pub names: Vec<String>,
    pub subs: Vec<Sub>,
    pub stale: bool,
    pub db_error: String,
    pub notices: Vec<String>,
    pub tick: u64,
    pub rates: VecDeque<(i64, [Option<Flow>; 3])>,
}
pub struct Engine {
    pub state: Arc<Mutex<Live>>,
    pub settings: Arc<Mutex<(Config, u64, store::Pending)>>,
    stop: Arc<AtomicBool>,
    worker: Option<thread::JoinHandle<()>>,
}
impl Engine {
    pub fn start(wake: Wake, path: PathBuf, cfg: Config) -> anyhow::Result<Self> {
        let mut db = Db::open(&path)?;
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()?;
        let state = Arc::new(Mutex::new(Live::default()));
        let settings = Arc::new(Mutex::new((cfg, 0, store::Pending::default())));
        let stop = Arc::new(AtomicBool::new(false));
        let mut engine = Self {
            state: state.clone(),
            settings: settings.clone(),
            stop: stop.clone(),
            worker: None,
        };
        engine.worker = Some(thread::spawn(move || {
            let mut ctl = None;
            let mut tracker = Tracker::default();
            let mut last_settings = None;
            let mut source = None;
            let mut next_attempt = 0;
            let mut failure = String::new();
            let mut delay = 1;
            let mut last_day = None;
            let mut active = String::new();
            let mut adapter_names = vec![];
            #[cfg(windows)]
            let mut selected_index = None;
            let mut sublist = vec![];
            let mut stale = false;
            let mut counter = 0u64;
            while !stop.load(Ordering::Relaxed) {
                let begin = Instant::now();
                let (cfg, revision) = {
                    let mut g = settings.lock().unwrap();
                    if g.2.full()
                        && let Err(e) = g.2.flush(&mut db)
                    {
                        drop(g);
                        state.lock().unwrap().db_error = format!("保存失败，暂停采集并重试：{e}");
                        wake.notify();
                        thread::park_timeout(Duration::from_secs(1));
                        continue;
                    }
                    (g.0.clone(), g.1)
                };
                if last_settings != Some(revision) {
                    #[cfg(windows)]
                    {
                        selected_index = None;
                    }
                    ctl = None;
                    last_settings = Some(revision);
                    next_attempt = 0;
                    delay = 1;
                }
                let mut data = FrameData::default();
                if counter >= next_attempt {
                    let status = (|| -> anyhow::Result<Vec<Raw>> {
                        if ctl.is_none() {
                            let secret = if cfg.endpoint.is_empty() {
                                String::new()
                            } else {
                                match std::env::var("CLASHFLUX_SECRET") {
                                    Ok(value) => value,
                                    Err(_) => db.secret()?,
                                }
                            };
                            ctl = Some(clash::discover(&cfg.endpoint, &secret)?);
                        }
                        rt.block_on(ctl.as_ref().unwrap().read())
                    })();
                    match status {
                        Ok(raw) => {
                            let next = ctl.as_ref().unwrap().source();
                            if source.as_ref() != Some(&next) {
                                tracker.reset_clash();
                                source = Some(next);
                            }
                            tracker.sample(raw, &mut data);
                            delay = 1;
                            failure.clear();
                        }
                        Err(e) => {
                            ctl = None;
                            failure = e.to_string();
                            next_attempt = counter + delay;
                            delay = (delay * 2).min(8);
                        }
                    };
                }
                let transport = ctl
                    .as_ref()
                    .map(|c| c.name().to_owned())
                    .unwrap_or_default();
                // Routing and full adapter tables can be large on machines with
                // virtual interfaces. Poll only the selected interface between scans.
                #[cfg(windows)]
                let quick = selected_index
                    .filter(|_| !counter.is_multiple_of(10))
                    .and_then(|index| platform::counters(index, &active));
                #[cfg(not(windows))]
                let quick: Option<Flow> = None;
                if let Some(value) = quick {
                    tracker.adapter(&active, value, &mut data);
                } else {
                    let adapters = platform::adapters();
                    let selected = if cfg.adapter.is_empty() {
                        adapters.iter().max_by_key(|a| {
                            (a.route, a.hardware, a.name == active, a.value.total())
                        })
                    } else {
                        adapters.iter().find(|a| a.name == cfg.adapter)
                    };
                    active = selected.map(|a| a.name.clone()).unwrap_or_default();
                    #[cfg(windows)]
                    {
                        selected_index = selected.map(|a| a.index);
                    }
                    if let Some(a) = selected {
                        tracker.adapter(&a.name, a.value, &mut data)
                    }
                    adapter_names = adapters.into_iter().map(|a| a.name).collect();
                    adapter_names.sort();
                }
                if counter.is_multiple_of(30) {
                    match clash::profiles() {
                        Some(list) => {
                            sublist = list;
                            stale = false
                        }
                        None => stale = true,
                    }
                }
                let date = Local::now();
                let day = date.date_naive();
                let t = date.timestamp();
                let mut notices = Vec::new();
                let result = (|| -> anyhow::Result<()> {
                    let mut guard = settings.lock().unwrap();
                    let changed_day = last_day != Some(day);
                    let (current, _, pending) = &mut *guard;
                    pending.add(&data, day, t, current, changed_day);
                    let check_alerts =
                        counter.is_multiple_of(5) && current.alerts.iter().any(|v| *v);
                    if changed_day
                        || !wake.resident()
                        || pending.samples >= 5
                        || check_alerts
                        || pending.full()
                    {
                        pending.flush(&mut db)?;
                    }
                    last_day = Some(day);
                    if check_alerts {
                        let rows = db.usage(1, 0, starts(day)[2], day, "")?;
                        let totals = store::periods(&rows, day);
                        let apps = if guard.0.alerts[2] {
                            db.usage(1, 1, day, day, "")?
                        } else {
                            Vec::new()
                        };
                        notices = db.alerts(alert_keyset(
                            &guard.0,
                            day,
                            totals[0].unwrap_or_default().total(),
                            totals[2].unwrap_or_default().total(),
                            &apps,
                            &sublist,
                        ))?;
                    }
                    Ok(())
                })();
                {
                    let mut s = state.lock().unwrap();
                    s.db_error = result.err().map(|e| e.to_string()).unwrap_or_default();
                    s.status.clone_from(&failure);
                    s.transport = transport;
                    s.adapter = active.clone();
                    if s.names != adapter_names {
                        s.names.clone_from(&adapter_names);
                    }
                    s.stale = stale;
                    s.subs.clone_from(&sublist);
                    s.notices.extend(notices);
                    s.rates.push_back((t, data.rates));
                    while s.rates.len() > 3601 {
                        s.rates.pop_front();
                    }
                    s.data = data;
                    s.tick += 1;
                }
                wake.notify();
                counter += 1;
                thread::park_timeout(Duration::from_secs(1).saturating_sub(begin.elapsed()));
            }
        }));
        Ok(engine)
    }
}
impl Engine {
    pub fn stop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(h) = self.worker.take() {
            h.thread().unpark();
            let _ = h.join();
        }
    }
}
impl Drop for Engine {
    fn drop(&mut self) {
        self.stop();
    }
}

#[cfg(test)]
impl Engine {
    pub fn offline() -> Self {
        Self {
            state: Arc::new(Mutex::new(Live::default())),
            settings: Arc::new(Mutex::new((
                Config::default(),
                0,
                store::Pending::default(),
            ))),
            stop: Arc::new(AtomicBool::new(false)),
            worker: None,
        }
    }
}
