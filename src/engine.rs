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
    pub settings: Arc<Mutex<(Config, u64)>>,
    stop: Arc<AtomicBool>,
    worker: Option<thread::JoinHandle<()>>,
}
impl Engine {
    pub fn start(ctx: egui::Context, path: PathBuf, cfg: Config) -> Self {
        let state = Arc::new(Mutex::new(Live::default()));
        let settings = Arc::new(Mutex::new((cfg, 0)));
        let stop = Arc::new(AtomicBool::new(false));
        let mut engine = Self {
            state: state.clone(),
            settings: settings.clone(),
            stop: stop.clone(),
            worker: None,
        };
        engine.worker = Some(thread::spawn(move || {
            let mut db = match Db::open(&path) {
                Ok(db) => db,
                Err(e) => {
                    state.lock().unwrap().db_error = e.to_string();
                    return;
                }
            };
            let rt = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .expect("network runtime");
            let mut ctl = None;
            let mut tracker = Tracker::default();
            let mut last_settings = None;
            let mut previous_endpoint = String::new();
            let mut last_day = None;
            let mut active = String::new();
            let mut sublist = vec![];
            let mut stale = false;
            let mut counter = 0u64;
            while !stop.load(Ordering::Relaxed) {
                let begin = Instant::now();
                let (cfg, revision) = settings.lock().unwrap().clone();
                if last_settings != Some(revision) {
                    ctl = None;
                    last_settings = Some(revision);
                    if cfg.endpoint != previous_endpoint {
                        tracker.reset_clash();
                        previous_endpoint.clone_from(&cfg.endpoint);
                    }
                }
                let status = (|| -> anyhow::Result<Vec<Raw>> {
                    if ctl.is_none() {
                        let secret = if cfg.endpoint.is_empty() {
                            String::new()
                        } else {
                            std::env::var("CLASHFLUX_SECRET")
                                .ok()
                                .unwrap_or(db.secret()?)
                        };
                        ctl = Some(clash::discover(&cfg.endpoint, &secret)?);
                    }
                    rt.block_on(ctl.as_ref().unwrap().read())
                })();
                let transport = ctl
                    .as_ref()
                    .map(|c| c.name().to_owned())
                    .unwrap_or_default();
                let mut data = FrameData::default();
                let error = match status {
                    Ok(raw) => {
                        tracker.sample(raw, &mut data);
                        String::new()
                    }
                    Err(e) => {
                        ctl = None;
                        e.to_string()
                    }
                };
                let adapters = platform::adapters();
                let selected = if cfg.adapter.is_empty() {
                    adapters
                        .iter()
                        .max_by_key(|a| (a.route, a.hardware, a.name == active, a.value.total()))
                } else {
                    adapters.iter().find(|a| a.name == cfg.adapter)
                };
                active = selected.map(|a| a.name.clone()).unwrap_or_default();
                if let Some(a) = selected {
                    tracker.adapter(&a.name, a.value, &mut data)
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
                    let guard = settings.lock().unwrap();
                    if guard.1 != revision {
                        return Ok(());
                    }
                    db.record(&data, day, t, &guard.0, last_day != Some(day))?;
                    last_day = Some(day);
                    if counter.is_multiple_of(5) && guard.0.alerts.iter().any(|v| *v) {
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
                    s.status = error;
                    s.transport = transport;
                    s.adapter = active.clone();
                    s.names = adapters.into_iter().map(|a| a.name).collect();
                    s.names.sort();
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
                ctx.request_repaint();
                counter += 1;
                thread::park_timeout(Duration::from_secs(1).saturating_sub(begin.elapsed()));
            }
        }));
        engine
    }
}
impl Drop for Engine {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(h) = self.worker.take() {
            h.thread().unpark();
            let _ = h.join();
        }
    }
}

#[cfg(test)]
impl Engine {
    pub fn offline() -> Self {
        Self {
            state: Arc::new(Mutex::new(Live::default())),
            settings: Arc::new(Mutex::new((Config::default(), 0))),
            stop: Arc::new(AtomicBool::new(false)),
            worker: None,
        }
    }
}
