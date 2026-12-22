use crate::{
    charts::*,
    desktop::{Action, Desktop, Display},
    engine::Engine,
    model::*,
    store::{self, Db, Ranking},
    ui::*,
};
use chrono::{Datelike, Local, NaiveDate};
use eframe::egui::*;
use std::path::PathBuf;
use std::time::Instant;
mod overview;
mod settings;

const PAGES: [&str; 8] = [
    "流量概览",
    "实时连接",
    "应用统计",
    "网站统计",
    "节点统计",
    "历史统计",
    "我的订阅",
    "设置",
];

#[derive(Default)]
struct Overview {
    day: Option<NaiveDate>,
    before_today: [Option<Flow>; 4],
    totals: [Option<Flow>; 4],
    proxy: [Option<Flow>; 4],
    apps: Ranking,
    sites: Ranking,
    points: Vec<(i64, Flow)>,
    live_since: Option<i64>,
    first: String,
    last: String,
}

pub struct App {
    db: Db,
    path: PathBuf,
    worker: Engine,
    desktop: Desktop,
    cfg: Config,
    edit: Config,
    endpoint_draft: String,
    secret_draft: String,
    show_secret: bool,
    custom_days: [i32; 6],
    custom_retention: [bool; 6],
    pending_days: Option<[i32; 6]>,
    pending_save_at: Option<Instant>,
    saved_at: Option<Instant>,
    selected_set: usize,
    confirm: Option<usize>,
    scope: usize,
    page: usize,
    period: usize,
    minutes: i64,
    start: String,
    end: String,
    query: String,
    related: String,
    domain: String,
    group: bool,
    granularity: usize,
    archived: bool,
    expanded: Option<String>,
    conn_sort: (usize, bool),
    rank_sort: (usize, bool),
    last_window_size: Option<[f32; 2]>,
    cache: Overview,
    tick: u64,
    report: Ranking,
    past: store::Totals,
    archive: Vec<Row>,
    counts: [u64; 6],
    dirty: bool,
    hidden: bool,
    quit: bool,
    minimized: bool,
    error: String,
    query_error: String,
    notice: String,
    shell_error: String,
    last_key: String,
    logo: Option<TextureHandle>,
}

fn theme(ctx: &Context, t: usize) {
    ctx.set_theme(match t {
        1 => ThemePreference::Light,
        2 => ThemePreference::Dark,
        _ => ThemePreference::System,
    });
}

fn sum_label(f: Option<Flow>) -> String {
    f.map(|f| format!("下载 {}    上传 {}", bytes(f.down), bytes(f.up)))
        .unwrap_or_else(|| "当前周期无记录".into())
}

impl App {
    pub fn new(
        path: PathBuf,
        db: Db,
        cfg: Config,
        wake: crate::engine::Wake,
        launched_at_startup: bool,
    ) -> anyhow::Result<Self> {
        let worker = Engine::start(wake.clone(), path.clone(), cfg.clone())?;
        let desktop = Desktop::start(wake);
        Ok(Self::with_services(
            path,
            db,
            cfg,
            worker,
            desktop,
            launched_at_startup,
        ))
    }

    pub fn saved_window_size(&self) -> [f32; 2] {
        self.cfg
            .window_size
            .map(|[w, h]| [w.clamp(834., 3840.), h.clamp(575., 2160.)])
            .unwrap_or([1180., 754.])
    }

    fn clear_records(&mut self, i: usize) -> anyhow::Result<()> {
        let mut guard = self.worker.settings.lock().unwrap();
        guard.2.flush(&mut self.db)?;
        self.db.clear(i)?;
        let _ = self.db.compact();
        Ok(())
    }

    pub(super) fn compact_db(&mut self) -> anyhow::Result<()> {
        let mut guard = self.worker.settings.lock().unwrap();
        guard.2.flush(&mut self.db)?;
        self.db.compact()
    }

    fn save_window_size(&mut self) {
        let Some([w, h]) = self.last_window_size else {
            return;
        };
        if !(800.0..=4096.0).contains(&w) || !(520.0..=2560.0).contains(&h) {
            return;
        }
        let next = [w.round(), h.round()];
        let changed = self
            .cfg
            .window_size
            .is_none_or(|[ow, oh]| (ow - next[0]).abs() >= 2. || (oh - next[1]).abs() >= 2.);
        if !changed {
            return;
        }
        let mut c = self.cfg.clone();
        c.window_size = Some(next);
        self.edit.window_size = Some(next);
        let _ = self.commit(c, None);
    }

    fn copy_with_toast(&mut self, ctx: &Context, text: &str, label: &str) {
        ctx.copy_text(text.to_owned());
        self.notice = format!("已复制{label}");
        self.saved_at = Some(Instant::now());
    }

    fn with_services(
        path: PathBuf,
        db: Db,
        cfg: Config,
        worker: Engine,
        desktop: Desktop,
        launched_at_startup: bool,
    ) -> Self {
        let day = Local::now().date_naive();
        let hidden = cfg!(windows) && (cfg.hidden || launched_at_startup);
        let endpoint_draft = cfg.endpoint.clone();
        let custom_days = cfg.days;
        Self {
            worker,
            desktop,
            db,
            path,
            edit: cfg.clone(),
            cfg,
            endpoint_draft,
            secret_draft: String::new(),
            show_secret: false,
            custom_days,
            custom_retention: [false; 6],
            pending_days: None,
            pending_save_at: None,
            saved_at: None,
            selected_set: 0,
            confirm: None,
            page: 0,
            scope: 1,
            period: 0,
            minutes: 15,
            start: day.with_day(1).unwrap().to_string(),
            end: day.to_string(),
            query: String::new(),
            related: String::new(),
            domain: String::new(),
            group: true,
            granularity: 0,
            archived: false,
            expanded: None,
            conn_sort: (0, true),
            rank_sort: (3, true),
            last_window_size: None,
            cache: Overview::default(),
            tick: 0,
            report: Vec::new(),
            past: store::Totals::new(),
            archive: vec![],
            counts: [0; 6],
            dirty: true,
            hidden,
            quit: false,
            minimized: false,
            error: String::new(),
            query_error: String::new(),
            notice: String::new(),
            shell_error: String::new(),
            last_key: String::new(),
            logo: None,
        }
    }

    pub fn wait_for_window(&mut self) -> bool {
        while self.hidden && !self.quit {
            self.tick(None);
            if self.hidden && !self.quit {
                std::thread::park_timeout(std::time::Duration::from_secs(2));
            }
        }
        !self.quit
    }

    pub fn finish(&mut self) -> anyhow::Result<()> {
        self.flush_debounced_save(None);
        self.save_window_size();
        self.worker.stop();
        self.worker.settings.lock().unwrap().2.flush(&mut self.db)
    }

    pub fn open(&mut self, ctx: &Context) -> Window<'_> {
        if let Err(e) = self.worker.settings.lock().unwrap().2.flush(&mut self.db) {
            self.error = e.to_string();
        }
        fonts(ctx);
        theme(ctx, self.cfg.theme);
        self.logo = Some(ctx.load_texture(
            "ClashFlux",
            ColorImage::from_rgba_unmultiplied([128, 128], &crate::desktop::logo(128)),
            TextureOptions::LINEAR,
        ));
        self.dirty = true;
        Window(self)
    }

    pub fn release_window(&mut self) -> bool {
        self.flush_debounced_save(None);
        self.save_window_size();
        self.logo = None;
        self.past = store::Totals::new();
        self.minimized = false;
        self.report = Vec::new();
        self.archive = Vec::new();
        self.cache = Overview::default();
        self.dirty = true;
        self.hidden && !self.quit
    }

    fn nav(&mut self, page: usize) {
        if self.page == 7 && page != 7 {
            if self.selected_set == 1 {
                self.commit_endpoint_draft(None);
                self.commit_secret_draft(None);
            }
            self.flush_debounced_save(None);
        }
        self.page = page;
        self.related.clear();
        self.domain.clear();
        self.query.clear();
        self.expanded = None;
        self.period = if page == 5 { 2 } else { 0 };
        self.archived = false;
        self.conn_sort = (0, true);
        self.rank_sort = (if page == 5 { 0 } else { 3 }, true);
        self.dirty = true;
        self.notice.clear();
        self.saved_at = None;
        if (1..=4).contains(&page) && self.scope == 0 || page == 4 {
            self.scope = 1;
        }
    }

    fn range(&self) -> Option<(NaiveDate, NaiveDate)> {
        let day = Local::now().date_naive();
        if self.period == 4 {
            let a = self.start.parse::<NaiveDate>().ok()?;
            let b = self.end.parse::<NaiveDate>().ok()?;
            (a <= b && a.year() >= 1970 && b.year() <= 9999).then_some((a, b))
        } else {
            Some((starts(day)[self.period], day))
        }
    }

    fn refresh(&mut self) -> anyhow::Result<()> {
        let day = Local::now().date_naive();
        let new_day = self.cache.day != Some(day);
        let reload = self.dirty || new_day;
        self.cache.day = Some(day);
        let widgets_need_totals = (self.cfg.taskbar
            && (self.cfg.bar.items[4] || self.cfg.bar.items[5]))
            || (self.cfg.floating && (self.cfg.float.items[4] || self.cfg.float.items[5]));
        let visible = !self.hidden && !self.minimized;
        if widgets_need_totals && (reload || self.tick.is_multiple_of(5)) {
            let daily = self.db.usage(1, 0, starts(day)[2], day, "")?;
            self.cache.proxy = store::periods(&daily, day);
        }
        if !visible {
            return Ok(());
        }
        if reload {
            self.archive = Vec::new();
            self.report = Vec::new();
            self.past = store::Totals::new();
            self.cache.apps = Vec::new();
            self.cache.sites = Vec::new();
            self.cache.points = Vec::new();
        }
        if self.page == 0 {
            if reload {
                let prev =
                    self.db
                        .usage(self.scope, 0, starts(day)[3], day.pred_opt().unwrap(), "")?;
                self.cache.before_today = store::periods(&prev, day);
                self.cache.first = prev.last().map(|x| x.0.clone()).unwrap_or_default();
                self.cache.last = prev.first().map(|x| x.0.clone()).unwrap_or_default();
            }
            self.cache.totals = self.cache.before_today;
            if let Some((d, f)) = self.db.usage(self.scope, 0, day, day, "")?.pop() {
                if self.cache.first.is_empty() {
                    self.cache.first = d.clone()
                }
                self.cache.last = d;
                for n in &mut self.cache.totals {
                    *n.get_or_insert(Flow::default()) += f;
                }
            }
            if self.scope != 0 && (reload || self.tick.is_multiple_of(5)) {
                let mut apps = self.db.usage(self.scope, 1, day, day, "")?;
                let mut sites = merge_domains(self.db.usage(self.scope, 2, day, day, "")?);
                apps.truncate(4);
                sites.truncate(4);
                self.cache.apps = apps;
                self.cache.sites = sites;
            }
            let from = now() - 60 * self.minutes;
            let points = &mut self.cache.points;
            if reload {
                // Include one extra minute before `from` so the curve anchors cleanly to the left axis.
                *points = self.db.trend(self.scope, from - 60)?;
            }
            let state = self.worker.state.lock().unwrap();
            self.cache.live_since = state.rates.front().map(|s| s.0);
            points.retain(|x| {
                x.0 >= from - 60 && self.cache.live_since.is_none_or(|first| x.0 + 60 <= first)
            });
            points.extend(
                state
                    .rates
                    .iter()
                    .filter(|v| v.0 >= from)
                    .filter_map(|v| Some((v.0, v.1[self.scope]?))),
            );
            return Ok(());
        }
        if !reload {
            let frequency = if self.page == 7 { 30 } else { 5 };
            if !self.tick.is_multiple_of(frequency)
                || self.range().is_some_and(|(_, end)| end < day)
            {
                return Ok(());
            }
        }
        if self.page == 7 && self.selected_set == 5 {
            self.counts = self.db.counts()?
        }
        if let Some((a, b)) = self.range() {
            if self.page == 1 && self.archived {
                self.archive = self.db.history(self.scope, a, b)?
            }
            if (2..=5).contains(&self.page) {
                let kind = if self.page == 5 { 0 } else { self.page - 1 };
                let mut list = if kind != 0 && a < day && day <= b {
                    if reload {
                        self.past = self.db.totals(
                            self.scope,
                            kind,
                            a,
                            day.pred_opt().unwrap(),
                            &self.related,
                        )?;
                    }
                    let mut totals = self.past.clone();
                    for (name, flow) in self.db.totals(self.scope, kind, day, b, &self.related)? {
                        *totals.entry(name).or_default() += flow;
                    }
                    store::ranked(totals)
                } else {
                    self.db.usage(self.scope, kind, a, b, &self.related)?
                };
                if self.page == 3 && self.related.is_empty() && self.group {
                    if self.domain.is_empty() {
                        list = merge_domains(list)
                    } else {
                        list.retain(|(k, _)| root_domain(k) == self.domain)
                    }
                }
                if self.page == 5 && self.granularity > 0 {
                    let mut map = std::collections::BTreeMap::new();
                    for (day, f) in list {
                        let k = if self.granularity == 1 {
                            day.parse::<NaiveDate>()?.format("%G-W%V").to_string()
                        } else {
                            day[..7].to_string()
                        };
                        *map.entry(k).or_insert(Flow::default()) += f;
                    }
                    list = map.into_iter().rev().collect();
                }
                self.report = list;
            }
        } else {
            self.report.clear();
            self.archive.clear();
        }
        Ok(())
    }

    fn show_window(&mut self, ctx: Option<&Context>) {
        self.hidden = false;
        self.dirty = true;
        let Some(ctx) = ctx else { return };
        ctx.send_viewport_cmd(ViewportCommand::Visible(true));
        ctx.send_viewport_cmd(ViewportCommand::Minimized(false));
        ctx.send_viewport_cmd(ViewportCommand::Focus);
    }

    fn tick(&mut self, ctx: Option<&Context>) {
        while let Ok(event) = self.desktop.events.try_recv() {
            match event {
                Action::Show => self.show_window(ctx),
                Action::Quit => {
                    self.quit = true;
                    if let Some(ctx) = ctx {
                        ctx.send_viewport_cmd(ViewportCommand::Close);
                    }
                }
                Action::Problem(e) => self.shell_error = e,
                Action::Bar(_) | Action::Float(_) => {
                    let mut c = self.cfg.clone();
                    if let Action::Bar(on) = event {
                        c.taskbar = on;
                        self.edit.taskbar = on
                    }
                    if let Action::Float(on) = event {
                        c.floating = on;
                        self.edit.floating = on
                    }
                    if let Err(e) = self.commit(c, None) {
                        self.error = e.to_string()
                    }
                }
                Action::FloatPos(x, y) => {
                    let pos = Some([x, y]);
                    if self.cfg.float_pos != pos {
                        let mut c = self.cfg.clone();
                        c.float_pos = pos;
                        self.edit.float_pos = pos;
                        if let Err(e) = self.commit(c, None) {
                            self.error = e.to_string();
                        }
                    }
                }
                Action::FloatLock(locked) => {
                    if self.cfg.float_locked != locked {
                        let mut c = self.cfg.clone();
                        c.float_locked = locked;
                        self.edit.float_locked = locked;
                        if let Err(e) = self.commit(c, None) {
                            self.error = e.to_string();
                        }
                    }
                }
                Action::FloatReset => {
                    if self.cfg.float_pos.is_some() {
                        let mut c = self.cfg.clone();
                        c.float_pos = None;
                        self.edit.float_pos = None;
                        if let Err(e) = self.commit(c, None) {
                            self.error = e.to_string();
                        }
                    }
                }
            }
        }
        if let Some(ctx) = ctx {
            if ctx.input(|i| i.viewport().close_requested()) {
                self.flush_debounced_save(Some(ctx));
                self.save_window_size();
                self.hidden = !self.quit && cfg!(windows) && self.cfg.background;
                return;
            }
            let (minimized, inner_rect) = ctx.input(|i| {
                (
                    i.viewport().minimized == Some(true),
                    i.viewport().inner_rect,
                )
            });
            if self.minimized != minimized {
                self.minimized = minimized;
                self.dirty = true
            }
            if !minimized
                && !self.hidden
                && let Some(rect) = inner_rect
                && rect.width() >= 800.
                && rect.height() >= 520.
            {
                self.last_window_size = Some([rect.width(), rect.height()]);
            }
        }
        let tick = self.worker.state.lock().unwrap().tick;
        let key = format!(
            "{}:{}:{}:{}:{}:{}:{}:{}:{}:{}:{}:{}",
            self.page,
            self.scope,
            self.minutes,
            self.period,
            self.start,
            self.end,
            self.group,
            self.domain,
            self.related,
            self.granularity,
            self.archived,
            self.selected_set
        );
        if self.last_key != key {
            self.last_key = key;
            self.dirty = true;
        }
        if tick != self.tick || self.dirty || self.hidden {
            self.tick = tick;
            let signal = self.path.with_file_name("activate");
            if signal.exists() && std::fs::remove_file(signal).is_ok() {
                self.show_window(ctx);
            }
            if !self.query_error.is_empty() {
                self.dirty = true;
            }
            self.query_error = self
                .refresh()
                .err()
                .map(|e| e.to_string())
                .unwrap_or_default();
            self.dirty = false;
            let mut s = self.worker.state.lock().unwrap();
            let spark_scope = usize::from(
                self.cfg.float.items[0]
                    || self.cfg.float.items[1]
                    || !(self.cfg.float.items[2] || self.cfg.float.items[3]),
            );
            let sparkline = if self.cfg.floating {
                let n = s.rates.len();
                s.rates
                    .iter()
                    .skip(n.saturating_sub(36))
                    .filter_map(|(_, r)| r[spark_scope])
                    .collect()
            } else {
                Vec::new()
            };
            self.desktop.update(Some(Display {
                config: self.cfg.clone(),
                rates: s.data.rates,
                totals: self.cache.proxy,
                left: s.subs.iter().find(|v| v.active).and_then(Sub::left),
                sparkline,
                notices: std::mem::take(&mut s.notices),
            }));
        }
    }

    fn custom_date_row(&mut self, ui: &mut Ui, p: Palette) {
        if self.period != 4 {
            return;
        }
        toolbar_row(ui, |ui| {
            ui.label(
                RichText::new("日期范围")
                    .font(font_regular(12.5))
                    .color(p.sub),
            );
            ui.add_sized(
                vec2(104., CONTROL_H),
                TextEdit::singleline(&mut self.start)
                    .font(font_mono(13.))
                    .margin(Margin::symmetric(8, 6))
                    .hint_text("YYYY-MM-DD"),
            );
            ui.label(RichText::new("至").font(font_regular(13.)).color(p.sub));
            ui.add_sized(
                vec2(104., CONTROL_H),
                TextEdit::singleline(&mut self.end)
                    .font(font_mono(13.))
                    .margin(Margin::symmetric(8, 6))
                    .hint_text("YYYY-MM-DD"),
            );
            if self.range().is_none() {
                ui.label(
                    RichText::new("格式应为 YYYY-MM-DD，且起始日期不能晚于结束日期")
                        .font(font_regular(12.5))
                        .color(p.warn),
                );
            }
        });
    }

    fn period_caption(&self) -> Option<String> {
        if self.period == 4 {
            return None;
        }
        let (from, to) = self.range()?;
        Some(match self.period {
            0 => to.to_string(),
            3 => "全部已保留记录".into(),
            _ => format!("{from} 至 {to}"),
        })
    }

    fn connections(&mut self, ui: &mut Ui, p: Palette) {
        let mut goto_data_settings = false;
        let mut rows: Vec<Row> = {
            let s = self.worker.state.lock().unwrap();
            let list = if self.archived {
                &self.archive
            } else {
                &s.data.rows
            };
            let term = self.query.to_lowercase();
            list.iter()
                .filter(|r| {
                    r.scope == self.scope
                        && (term.is_empty()
                            || [r.app.as_str(), &r.host, &r.ip, &r.node, &r.rule, &r.net]
                                .iter()
                                .any(|v| v.to_lowercase().contains(&term)))
                })
                .cloned()
                .collect()
        };
        let (sort_col, sort_desc) = self.conn_sort;
        if sort_col >= 3 {
            let archived = self.archived;
            rows.sort_by(|a, b| {
                let key = |r: &Row| match sort_col {
                    3 if archived => r.counter.down,
                    3 => r.rate.down,
                    4 if archived => r.counter.up,
                    4 => r.rate.up,
                    _ => r.counter.total(),
                };
                let ord = key(a)
                    .cmp(&key(b))
                    .then_with(|| a.counter.total().cmp(&b.counter.total()));
                if sort_desc { ord.reverse() } else { ord }
            });
        }

        // Row 1: Unified exact-height 32px toolbar row.
        let search_w = if ui.available_width() < 700. {
            190.
        } else {
            250.
        };
        toolbar_row(ui, |ui| {
            let mut index = usize::from(self.archived);
            segment_soft(ui, p, &mut index, &["当前连接", "连接历史"], 82.);
            self.archived = index == 1;
            search_box(
                ui,
                p,
                &mut self.query,
                "搜索应用、目标、节点、规则",
                search_w,
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                pill_badge(ui, p.surface_alt, p.sub, &format!("{} 条连接", rows.len()));
            });
        });

        // Row 2 (only in 连接历史): compact 32px period picker + inline right caption.
        if self.archived {
            let show_date = ui.available_width() >= 720.;
            toolbar_row(ui, |ui| {
                segment_soft(
                    ui,
                    p,
                    &mut self.period,
                    &["今日", "本周", "本月", "全部", "自定义"],
                    56.,
                );
                if show_date && let Some(dates) = self.period_caption() {
                    ui.label(RichText::new(dates).font(font_regular(12.5)).color(p.sub));
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if self.cfg.days[5] != 0 {
                        ui.label(
                            RichText::new("最近 1000 条 · 按观测日统计")
                                .font(font_regular(12.))
                                .color(p.muted),
                        );
                    } else if !rows.is_empty()
                        && secondary_button(ui, p, "开启连接历史 ›").clicked()
                    {
                        goto_data_settings = true;
                    }
                });
            });
            self.custom_date_row(ui, p);
        }

        if rows.is_empty() {
            ui.add_space(4.);
            card(p).show(ui, |ui| {
                ui.set_width(ui.available_width());
                if self.archived && self.cfg.days[5] == 0 && self.query.is_empty() {
                    empty_state(
                        ui,
                        p,
                        "连接历史明细默认未开启",
                        "开启后将按观测日记录单条连接，方便回溯排查历史访问",
                    );
                    ui.vertical_centered(|ui| {
                        if secondary_button(ui, p, "前往数据管理开启 ›").clicked() {
                            goto_data_settings = true;
                        }
                    });
                    ui.add_space(10.);
                } else {
                    empty_state(
                        ui,
                        p,
                        if !self.query.is_empty() {
                            "没有匹配的连接"
                        } else if self.archived {
                            "所选日期没有连接记录"
                        } else {
                            "暂无活动连接"
                        },
                        if !self.query.is_empty() {
                            "尝试清空或调整搜索关键词"
                        } else if self.archived {
                            "请尝试切换其他时间范围"
                        } else {
                            "发起网络请求后将实时显示在这里"
                        },
                    );
                }
            });
            if goto_data_settings {
                self.nav(7);
                self.selected_set = 5;
            }
            return;
        }
        if goto_data_settings {
            self.nav(7);
            self.selected_set = 5;
            return;
        }

        let mut copy_req: Option<(String, &'static str)> = None;
        if let Some(id) = &self.expanded
            && let Some(r) = rows.iter().find(|v| &v.id == id)
        {
            let mut close_detail = false;
            card(p)
                .inner_margin(Margin::symmetric(16, 12))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.spacing_mut().item_spacing.y = 7.;
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(format!("{}   →   {}", r.app, r.host))
                                .font(font_semibold(14.5))
                                .color(p.text),
                        );
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if secondary_button(ui, p, "收起").clicked() {
                                close_detail = true;
                            }
                            if !r.ip.is_empty() && secondary_button(ui, p, "复制 IP").clicked() {
                                copy_req = Some((format!("{}:{}", r.ip, r.port), "目标地址"));
                            }
                            if secondary_button(ui, p, "复制目标").clicked() {
                                copy_req = Some((r.host.clone(), "目标域名"));
                            }
                        });
                    });
                    ui.horizontal_wrapped(|ui| {
                        pill_badge(ui, p.selected, p.blue, &r.net.to_uppercase());
                        pill_badge(ui, p.surface_alt, p.text, &format!("{}:{}", r.ip, r.port));
                        pill_badge(ui, p.surface_alt, p.text, &format!("节点  {}", r.node));
                        if !r.rule.is_empty() {
                            pill_badge(ui, p.surface_alt, p.sub, &format!("规则  {}", r.rule));
                        }
                    });
                    let t = if self.archived { r.seen } else { now() };
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(format!(
                                "开始  {}    ·    时长  {} 秒",
                                format_time(r.start, "%m-%d %H:%M:%S"),
                                if r.start > 0 { (t - r.start).max(0) } else { 0 }
                            ))
                            .font(font_regular(12.5))
                            .color(p.sub),
                        );
                        if self.archived {
                            ui.label(
                                RichText::new(format!(
                                    "·    最后活动  {}",
                                    format_time(t, "%Y-%m-%d %H:%M:%S")
                                ))
                                .font(font_regular(12.5))
                                .color(p.sub),
                            );
                        }
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            ui.label(
                                RichText::new(format!("↑ {}", bytes(r.counter.up)))
                                    .font(font_medium(12.5))
                                    .color(p.green),
                            );
                            ui.add_space(6.);
                            ui.label(
                                RichText::new(format!("↓ {}", bytes(r.counter.down)))
                                    .font(font_medium(12.5))
                                    .color(p.blue),
                            );
                        });
                    });
                });
            if close_detail {
                self.expanded = None;
            }
        }

        let labels = if self.archived {
            ["应用", "目标", "代理节点", "下载", "上传", "合计"]
        } else {
            ["应用", "目标", "节点", "↓ 下载", "↑ 上传", "累计"]
        };
        let widths = if ui.available_width() < 740. {
            [0.18, 0.42, 0.58, 0.72, 0.86, 1.]
        } else {
            [0.18, 0.47, 0.65, 0.77, 0.89, 1.]
        };

        table_frame(p).show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 0.;
            if let Some(col) = table_header(ui, p, &labels, &widths, &[3, 4, 5], self.conn_sort) {
                if self.conn_sort.0 == col {
                    self.conn_sort.1 = !self.conn_sort.1;
                } else {
                    self.conn_sort = (col, true);
                }
            }
            let total_rows = rows.len();
            ScrollArea::vertical()
                .id_salt(("connections", self.scope, self.archived))
                .auto_shrink([false, false])
                .show_rows(ui, ROW_HEIGHT, total_rows, |ui, range| {
                    for (offset, r) in rows[range.clone()].iter().enumerate() {
                        let is_last = range.start + offset + 1 == total_rows;
                        let a = if self.archived {
                            bytes(r.counter.down)
                        } else {
                            speed(r.rate.down)
                        };
                        let b = if self.archived {
                            bytes(r.counter.up)
                        } else {
                            speed(r.rate.up)
                        };
                        let active_down = !self.archived && r.rate.down > 0;
                        let active_up = !self.archived && r.rate.up > 0;
                        let app_label = display_app_name(&r.app);
                        let result = line(
                            ui,
                            p,
                            &[
                                app_label,
                                &r.host,
                                &r.node,
                                &a,
                                &b,
                                &bytes(r.counter.total()),
                            ],
                            &widths,
                            RowKind::Connection {
                                selected: self.expanded.as_ref() == Some(&r.id),
                                active_down,
                                active_up,
                                idle_down: !self.archived && r.rate.down == 0,
                                idle_up: !self.archived && r.rate.up == 0,
                            },
                            is_last,
                        );
                        result.context_menu(|ui| {
                            if ui.button("复制目标域名 / IP").clicked() {
                                copy_req = Some((r.host.clone(), "目标"));
                                ui.close();
                            }
                            if !r.ip.is_empty() && ui.button("复制目标 IP:端口").clicked() {
                                copy_req = Some((format!("{}:{}", r.ip, r.port), "目标地址"));
                                ui.close();
                            }
                            if ui.button("复制应用名").clicked() {
                                copy_req = Some((r.app.clone(), "应用名"));
                                ui.close();
                            }
                            if ui.button("复制代理节点").clicked() {
                                copy_req = Some((r.node.clone(), "代理节点"));
                                ui.close();
                            }
                        });
                        if result
                            .on_hover_ui(|ui| {
                                ui.spacing_mut().item_spacing.y = 3.;
                                ui.label(
                                    RichText::new(format!("{}  →  {}", r.app, r.host))
                                        .font(font_semibold(13.))
                                        .color(p.text),
                                );
                                ui.label(
                                    RichText::new(format!("{}  ·  {}", r.node, r.rule))
                                        .font(font_regular(12.5))
                                        .color(p.sub),
                                );
                            })
                            .clicked()
                        {
                            self.expanded = if self.expanded.as_ref() == Some(&r.id) {
                                None
                            } else {
                                Some(r.id.clone())
                            }
                        }
                    }
                });
        });
        if let Some((text, label)) = copy_req {
            self.copy_with_toast(ui.ctx(), &text, label);
        }
    }

    fn ranking(&mut self, ui: &mut Ui, p: Palette) {
        let hist = self.page == 5;
        let avail_w = ui.available_width();

        if !self.related.is_empty() || !self.domain.is_empty() {
            let title = if !self.related.is_empty() {
                format!(
                    "{}  ·  {}",
                    self.related,
                    if self.page == 2 {
                        "访问的网站"
                    } else {
                        "访问此网站的应用"
                    }
                )
            } else {
                format!("{}  ·  子域名明细", self.domain)
            };
            toolbar_row(ui, |ui| {
                if secondary_button(ui, p, "‹  返回").clicked() {
                    if !self.related.is_empty() {
                        self.related.clear()
                    } else {
                        self.domain.clear()
                    }
                    self.query.clear();
                    self.dirty = true;
                }
                ui.add_space(4.);
                ui.add(Label::new(rich(&title, 15.)).truncate())
                    .on_hover_text(title);
            });
        }

        // Unified single-row 32px toolbar: period switcher on left, granularity or search + chip on right.
        let show_sites_chip =
            !hist && self.page == 3 && self.domain.is_empty() && self.related.is_empty();
        let search_w = if avail_w < 720. { 176. } else { 215. };
        let show_inline_date = avail_w >= if show_sites_chip { 820. } else { 710. };
        let search_hint = match self.page {
            2 if self.related.is_empty() => "搜索应用名",
            3 if !self.related.is_empty() => "搜索应用名",
            4 => "搜索代理节点",
            _ => "搜索域名或 IP",
        };

        toolbar_row(ui, |ui| {
            segment_soft(
                ui,
                p,
                &mut self.period,
                &["今日", "本周", "本月", "全部", "自定义"],
                56.,
            );
            if show_inline_date && let Some(dates) = self.period_caption() {
                ui.label(RichText::new(dates).font(font_regular(12.5)).color(p.sub));
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if hist {
                    segment_soft(ui, p, &mut self.granularity, &["按日", "按周", "按月"], 54.);
                } else {
                    search_box(ui, p, &mut self.query, search_hint, search_w);
                    if show_sites_chip {
                        chip_toggle(ui, p, &mut self.group, "合并主域名");
                    }
                }
            });
        });

        self.custom_date_row(ui, p);

        if hist && self.range().is_some() && !self.report.is_empty() {
            card(p)
                .inner_margin(Margin::symmetric(16, 12))
                .show(ui, |ui| {
                    history_bars(ui, p, &self.report);
                });
        }

        if !self.related.is_empty() {
            let today = Local::now().date_naive();
            let cutoff =
                store::cutoff(today, self.cfg.days[1]).max(store::cutoff(today, self.cfg.days[2]));
            if self.cfg.days[1..=2].contains(&0) {
                status_banner(ui, p, p.warn, "已停止保存应用与网站的关联记录");
            } else if self
                .range()
                .is_some_and(|(from, _)| from.to_string() < cutoff)
            {
                status_banner(
                    ui,
                    p,
                    p.blue,
                    &format!("根据当前保留设置，仅保留 {cutoff} 起的关联记录"),
                );
            }
        }

        if self.report.is_empty() || self.range().is_none() {
            card(p).show(ui, |ui| {
                empty_state(
                    ui,
                    p,
                    "所选范围暂无记录",
                    "尝试切换更宽的时间周期或检查采集状态",
                );
            });
            return;
        }

        let q = self.query.to_lowercase();
        let mut rows: Vec<_> = self
            .report
            .iter()
            .filter(|v| hist || q.is_empty() || v.0.to_lowercase().contains(&q))
            .collect();
        if rows.is_empty() {
            card(p).show(ui, |ui| {
                empty_state(ui, p, "没有匹配的记录", "尝试调整搜索关键词");
            });
            return;
        }
        let (sort_col, sort_desc) = self.rank_sort;
        rows.sort_by(|a, b| {
            let ord = match sort_col {
                0 => a.0.cmp(&b.0),
                1 => a.1.down.cmp(&b.1.down).then_with(|| a.0.cmp(&b.0)),
                2 => a.1.up.cmp(&b.1.up).then_with(|| a.0.cmp(&b.0)),
                _ => a.1.total().cmp(&b.1.total()).then_with(|| b.0.cmp(&a.0)),
            };
            if sort_desc { ord.reverse() } else { ord }
        });

        let mut sum = Flow::default();
        for r in &rows {
            sum += r.1;
        }

        // Compact 26px summary strip integrating totals, direction badges, hint and item count.
        let hint_text = if !hist && self.related.is_empty() && self.page != 4 {
            match self.page {
                2 => "点击应用查看网站",
                _ if self.group && self.domain.is_empty() => "点击主域名展开明细",
                _ => "点击网站反查应用",
            }
        } else {
            ""
        };
        ui.allocate_ui_with_layout(
            vec2(ui.available_width(), 26.),
            Layout::left_to_right(Align::Center),
            |ui| {
                ui.set_min_height(26.);
                ui.label(RichText::new("合计").font(font_regular(13.)).color(p.sub));
                ui.label(
                    RichText::new(bytes(sum.total()))
                        .font(font_semibold(15.))
                        .color(p.text),
                );
                pill_badge(
                    ui,
                    p.blue.gamma_multiply(if p.dark { 0.16 } else { 0.10 }),
                    p.blue,
                    &format!("↓ {}", bytes(sum.down)),
                );
                pill_badge(
                    ui,
                    p.green.gamma_multiply(if p.dark { 0.16 } else { 0.10 }),
                    p.green,
                    &format!("↑ {}", bytes(sum.up)),
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let meta = if hint_text.is_empty() {
                        format!("共 {} 项", rows.len())
                    } else {
                        format!("{hint_text}  ·  共 {} 项", rows.len())
                    };
                    ui.label(RichText::new(meta).font(font_regular(12.5)).color(p.muted));
                });
            },
        );

        let cols = if hist {
            [0.24, 0.43, 0.61, 0.78, 1.]
        } else {
            [0.38, 0.53, 0.68, 0.82, 1.]
        };
        let first = match self.page {
            2 if self.related.is_empty() => "应用",
            3 if !self.related.is_empty() => "应用",
            4 => "节点",
            5 => "时间",
            _ => "目标",
        };
        let is_app_col = first == "应用";
        let clickable = self.related.is_empty() && matches!(self.page, 2 | 3);
        let mut select = None;
        let mut copy_item: Option<String> = None;
        let max_total = rows.iter().map(|r| r.1.total()).max().unwrap_or(1).max(1);
        let total_rows = rows.len();
        let sortable_cols: &[usize] = if hist {
            &[0, 1, 2, 3, 4]
        } else {
            &[1, 2, 3, 4]
        };

        table_frame(p).show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 0.;
            if let Some(clicked_col) = table_header(
                ui,
                p,
                &[first, "下载", "上传", "合计", "占比"],
                &cols,
                sortable_cols,
                self.rank_sort,
            ) {
                let col = if clicked_col == 4 { 3 } else { clicked_col };
                if self.rank_sort.0 == col {
                    self.rank_sort.1 = !self.rank_sort.1;
                } else {
                    self.rank_sort = (col, true);
                }
            }
            ScrollArea::vertical()
                .auto_shrink([false, false])
                .id_salt((
                    "list",
                    self.page,
                    self.scope,
                    &self.related,
                    &self.domain,
                    self.group,
                ))
                .show_rows(ui, ROW_HEIGHT, total_rows, |ui, range| {
                    for (offset, (name, f)) in rows[range.clone()].iter().enumerate() {
                        let is_last = range.start + offset + 1 == total_rows;
                        let ratio = f.total() as f64 / sum.total().max(1) as f64;
                        let bar_ratio = f.total() as f32 / max_total as f32;
                        let share = format!("{:.1}%", ratio * 100.);
                        let label = if is_app_col {
                            display_app_name(name)
                        } else {
                            name.as_str()
                        };
                        let rsp = line(
                            ui,
                            p,
                            &[
                                label,
                                &bytes(f.down),
                                &bytes(f.up),
                                &bytes(f.total()),
                                &share,
                            ],
                            &cols,
                            RowKind::Rank {
                                ratio: bar_ratio,
                                badge: (!hist).then_some(first == "目标"),
                                clickable,
                            },
                            is_last,
                        );
                        rsp.context_menu(|ui| {
                            if ui.button(format!("复制{first}")).clicked() {
                                copy_item = Some((*name).clone());
                                ui.close();
                            }
                        });
                        if rsp.on_hover_text(name.as_str()).clicked() {
                            select = Some(name.clone());
                        }
                    }
                });
        });

        if let Some(text) = copy_item {
            self.copy_with_toast(ui.ctx(), &text, first);
        }
        if let Some(name) = select
            && clickable
        {
            if self.page == 3 && self.group && self.domain.is_empty() {
                self.domain = name
            } else {
                self.related = name
            }
            self.query.clear();
            self.dirty = true;
        }
    }

    fn subscriptions(&mut self, ui: &mut Ui, p: Palette) {
        let (stale, subs) = {
            let st = self.worker.state.lock().unwrap();
            (st.stale, st.subs.clone())
        };
        ui.label(
            RichText::new("只读读取 Clash Verge 本地订阅缓存，实际额度与计费倍率以服务商为准。")
                .font(font_regular(13.))
                .color(p.sub),
        );
        if stale {
            ui.add_space(4.);
            status_banner(
                ui,
                p,
                p.warn,
                "未能读取订阅缓存，请检查 Clash Verge 是否已安装。",
            );
        }
        if subs.is_empty() {
            ui.add_space(8.);
            card(p).show(ui, |ui| {
                empty_state(
                    ui,
                    p,
                    "暂无可用的订阅信息",
                    "请先在 Clash Verge 中导入并刷新远程订阅",
                );
            });
            return;
        }

        ui.add_space(4.);
        ScrollArea::vertical()
            .id_salt("subscriptions")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 12.;
                let current_ts = now();
                for sub in &subs {
                    ui.push_id(&sub.uid, |ui| {
                        let outline = if sub.active {
                            Stroke::new(1.3, p.blue.gamma_multiply(0.75))
                        } else {
                            Stroke::new(1., p.edge)
                        };
                        card(p)
                            .stroke(outline)
                            .inner_margin(Margin::symmetric(20, 16))
                            .show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                ui.spacing_mut().item_spacing.y = 12.;

                                ui.horizontal(|ui| {
                                    ui.label(
                                        RichText::new(&sub.name)
                                            .font(font_semibold(17.))
                                            .color(p.text),
                                    );
                                    if sub.active {
                                        pill_badge(ui, p.selected, p.blue, "当前使用");
                                    }
                                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                        ui.label(
                                            RichText::new(format!(
                                                "更新于 {}",
                                                format_time(sub.updated, "%Y-%m-%d %H:%M")
                                            ))
                                            .font(font_regular(12.5))
                                            .color(p.muted),
                                        );
                                    });
                                });

                                if let Some(left_bytes) = sub.left() {
                                    let ratio = (sub.used as f32 / sub.total as f32).clamp(0., 1.);
                                    let bar_c = if ratio >= 0.95 {
                                        p.danger
                                    } else if ratio >= 0.80 {
                                        p.warn
                                    } else {
                                        p.blue
                                    };
                                    ui.horizontal(|ui| {
                                        for (label, val) in [
                                            ("已用流量", bytes(sub.used)),
                                            ("剩余流量", bytes(left_bytes)),
                                            ("总配额", bytes(sub.total)),
                                        ] {
                                            ui.allocate_ui(vec2(138., 42.), |ui| {
                                                ui.set_min_width(134.);
                                                ui.vertical(|ui| {
                                                    ui.spacing_mut().item_spacing.y = 3.;
                                                    ui.label(
                                                        RichText::new(label)
                                                            .font(font_regular(12.))
                                                            .color(p.sub),
                                                    );
                                                    metric_inline(ui, &val, 16.5, p);
                                                });
                                            });
                                        }
                                        ui.with_layout(
                                            Layout::right_to_left(Align::Center),
                                            |ui| {
                                                ui.label(
                                                    RichText::new(format!("{:.1}%", ratio * 100.))
                                                        .font(font_bold(20.))
                                                        .color(bar_c),
                                                );
                                            },
                                        );
                                    });
                                    let (bar_r, _) = ui.allocate_exact_size(
                                        vec2(ui.available_width(), 8.),
                                        Sense::hover(),
                                    );
                                    progress_colored(ui.painter(), bar_r, ratio, bar_c, p);
                                } else {
                                    ui.label(
                                        RichText::new("服务商未提供流量配额信息")
                                            .font(font_regular(13.))
                                            .color(p.muted),
                                    );
                                }

                                row_divider(ui, p);

                                // Strictly center-aligned single-row footer matching ComboBox height.
                                toolbar_row(ui, |ui| {
                                    ui.label(
                                        RichText::new("到期日期")
                                            .font(font_regular(13.))
                                            .color(p.sub),
                                    );
                                    ui.label(
                                        RichText::new(format_time(sub.expire, "%Y-%m-%d"))
                                            .font(font_medium(13.5))
                                            .color(p.text),
                                    );
                                    if sub.expire > 0 {
                                        let diff_days = (sub.expire - current_ts) / 86400;
                                        if diff_days < 0 {
                                            pill_badge(
                                                ui,
                                                p.danger.gamma_multiply(if p.dark {
                                                    0.18
                                                } else {
                                                    0.10
                                                }),
                                                p.danger,
                                                "已过期",
                                            );
                                        } else if diff_days <= 7 {
                                            pill_badge(
                                                ui,
                                                p.warn.gamma_multiply(if p.dark {
                                                    0.18
                                                } else {
                                                    0.10
                                                }),
                                                p.warn,
                                                &format!("剩余 {diff_days} 天"),
                                            );
                                        } else {
                                            pill_badge(
                                                ui,
                                                p.surface_alt,
                                                p.sub,
                                                &format!("剩余 {diff_days} 天"),
                                            );
                                        }
                                    }

                                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                        let mut v =
                                            self.cfg.resets.get(&sub.uid).copied().unwrap_or(0);
                                        let show = |n| {
                                            if n == 0 {
                                                "未设置".into()
                                            } else {
                                                format!("每月 {n} 日")
                                            }
                                        };
                                        ComboBox::from_id_salt("reset")
                                            .selected_text(show(v))
                                            .width(104.)
                                            .show_ui(ui, |ui| {
                                                for n in 0..=31 {
                                                    ui.selectable_value(&mut v, n, show(n));
                                                }
                                            });
                                        if v != self.cfg.resets.get(&sub.uid).copied().unwrap_or(0)
                                        {
                                            self.edit.resets.insert(sub.uid.clone(), v);
                                            self.dirty = true;
                                        }
                                        ui.label(
                                            RichText::new("每月重置日")
                                                .font(font_regular(13.))
                                                .color(p.sub),
                                        );
                                    });
                                });
                            });
                    });
                }
            });

        if self.edit.resets != self.cfg.resets {
            let mut c = self.cfg.clone();
            c.resets.clone_from(&self.edit.resets);
            if let Err(e) = self.commit(c, None) {
                self.error = e.to_string();
                self.edit.resets.clone_from(&self.cfg.resets);
            }
        }
    }
}

const ROW_HEIGHT: f32 = 42.;

enum RowKind {
    Connection {
        selected: bool,
        active_down: bool,
        active_up: bool,
        idle_down: bool,
        idle_up: bool,
    },
    Rank {
        ratio: f32,
        badge: Option<bool>,
        clickable: bool,
    },
}

fn line(
    ui: &mut Ui,
    p: Palette,
    labels: &[&str],
    ends: &[f32],
    kind: RowKind,
    is_last: bool,
) -> Response {
    let clickable = matches!(
        kind,
        RowKind::Connection { .. }
            | RowKind::Rank {
                clickable: true,
                ..
            }
    );
    let (r, mut rsp) = ui.allocate_exact_size(
        vec2(ui.available_width(), ROW_HEIGHT),
        if clickable {
            Sense::click()
        } else {
            Sense::hover()
        },
    );
    if clickable {
        rsp = rsp.on_hover_cursor(CursorIcon::PointingHand);
    }

    let selected = matches!(kind, RowKind::Connection { selected: true, .. });
    let hovered = rsp.hovered() || rsp.has_focus();
    let fill = if selected {
        p.selected
    } else if hovered {
        p.surface_alt.gamma_multiply(0.75)
    } else {
        Color32::TRANSPARENT
    };

    let painter = ui.painter();
    if fill != Color32::TRANSPARENT {
        let corner = if is_last {
            CornerRadius {
                nw: 0,
                ne: 0,
                sw: 11,
                se: 11,
            }
        } else {
            CornerRadius::ZERO
        };
        painter.rect_filled(r, corner, fill);
    }
    if selected {
        painter.rect_filled(
            Rect::from_min_size(r.left_top() + vec2(0., 6.), vec2(3., r.height() - 12.)),
            1.5,
            p.blue,
        );
    }
    if !is_last {
        painter.hline(r.x_range(), r.bottom(), Stroke::new(1., p.edge_subtle));
    }

    let numeric = if ends.len() == 6 { 3 } else { 1 };
    let show_chevron = matches!(
        kind,
        RowKind::Rank {
            clickable: true,
            ..
        }
    );
    let mut begin = 0.;
    for (i, (s, end)) in labels.iter().zip(ends).enumerate() {
        let pad_l = if i == 0 { 16. } else { 10. };
        let pad_r = if i + 1 == ends.len() { 16. } else { 10. };
        let mut cell = Rect::from_min_max(
            pos2(r.left() + begin * r.width() + pad_l, r.top()),
            pos2(r.left() + end * r.width() - pad_r, r.bottom()),
        );
        let color = if let RowKind::Connection {
            active_down,
            active_up,
            idle_down,
            idle_up,
            ..
        } = kind
        {
            if i == numeric && active_down {
                p.blue
            } else if i == numeric + 1 && active_up {
                p.green
            } else if (i == numeric && idle_down) || (i == numeric + 1 && idle_up) {
                p.muted
            } else if i == ends.len() - 1 {
                p.text
            } else if i >= numeric {
                p.sub
            } else {
                p.text
            }
        } else if i >= numeric && i < ends.len() - 2 {
            p.sub
        } else {
            p.text
        };

        if i >= numeric {
            let mut text_right = cell.right();
            if i == ends.len() - 1 {
                if show_chevron {
                    right_font(
                        painter,
                        pos2(text_right, cell.center().y),
                        "›",
                        font_semibold(14.),
                        if hovered { p.blue } else { p.muted },
                    );
                    text_right -= 12.;
                }
                if let RowKind::Rank { ratio, .. } = kind {
                    let bar_w = (text_right - cell.left() - 52.).max(1.);
                    if bar_w > 12. {
                        progress(
                            painter,
                            Rect::from_min_size(
                                cell.left_center() - vec2(0., 2.5),
                                vec2(bar_w, 5.),
                            ),
                            ratio,
                            p,
                        );
                    }
                }
            }
            let font_size = if cell.width() < 80. { 12.5 } else { 13.5 };
            let is_active_speed = matches!(
                kind,
                RowKind::Connection {
                    active_down: true,
                    ..
                } if i == numeric
            ) || matches!(
                kind,
                RowKind::Connection {
                    active_up: true,
                    ..
                } if i == numeric + 1
            );
            let fid = if is_active_speed || i == ends.len() - 1 || (ends.len() == 5 && i == 3) {
                font_medium(font_size)
            } else {
                font_regular(font_size)
            };
            right_font(
                &painter.with_clip_rect(cell.intersect(ui.clip_rect())),
                pos2(text_right, cell.center().y),
                s,
                fid,
                color,
            );
        } else {
            if i == 0 {
                match kind {
                    RowKind::Rank {
                        badge: Some(site), ..
                    } => {
                        badge(ui, cell.left_center() + vec2(13., 0.), s, site);
                        cell.min.x += 36.;
                    }
                    RowKind::Connection { .. } => {
                        badge(ui, cell.left_center() + vec2(12., 0.), s, false);
                        cell.min.x += 34.;
                    }
                    _ => {}
                }
            }
            let fid = if i == 0 {
                font_medium(13.5)
            } else {
                font_regular(13.5)
            };
            ellipsis(painter, cell, s, fid, color);
        }
        begin = *end;
    }
    rsp
}

fn table_header(
    ui: &mut Ui,
    p: Palette,
    labels: &[&str],
    ends: &[f32],
    sortable: &[usize],
    active: (usize, bool),
) -> Option<usize> {
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 36.), Sense::hover());
    let painter = ui.painter();
    painter.rect_filled(
        r,
        CornerRadius {
            nw: 11,
            ne: 11,
            sw: 0,
            se: 0,
        },
        p.surface_alt,
    );
    painter.hline(r.x_range(), r.bottom(), Stroke::new(1., p.edge));

    let numeric = if ends.len() == 6 { 3 } else { 1 };
    let mut clicked = None;
    let mut begin = 0.;
    for (i, (s, end)) in labels.iter().zip(ends).enumerate() {
        let col_rect = Rect::from_min_max(
            pos2(r.left() + begin * r.width(), r.top()),
            pos2(r.left() + end * r.width(), r.bottom()),
        );
        let pad_l = if i == 0 { 16. } else { 10. };
        let pad_r = if i + 1 == ends.len() { 16. } else { 10. };
        let cell = Rect::from_min_max(
            pos2(col_rect.left() + pad_l, col_rect.top()),
            pos2(col_rect.right() - pad_r, col_rect.bottom()),
        );
        let can_sort = sortable.contains(&i);
        let is_active = can_sort && active.0 == i;
        let mut hovered = false;
        if can_sort {
            let resp = ui
                .interact(col_rect, ui.scope_id().with(("hdr", i, *s)), Sense::click())
                .on_hover_cursor(CursorIcon::PointingHand);
            hovered = resp.hovered();
            if hovered {
                painter.rect_filled(
                    col_rect.shrink2(vec2(2., 3.)),
                    6,
                    p.hover.gamma_multiply(0.65),
                );
            }
            if resp.clicked() {
                clicked = Some(i);
            }
        }
        let color = if i == numeric {
            p.blue
        } else if i == numeric + 1 {
            p.green
        } else if is_active || hovered {
            p.text
        } else {
            p.sub
        };
        let label = if is_active {
            format!("{s} {}", if active.1 { "▾" } else { "▴" })
        } else {
            (*s).to_owned()
        };
        let fid = font_medium(12.5);
        if i >= numeric {
            right_font(
                &painter.with_clip_rect(cell.intersect(ui.clip_rect())),
                pos2(cell.right(), cell.center().y),
                label,
                fid,
                color,
            );
        } else {
            ellipsis(painter, cell, &label, fid, color);
        }
        begin = *end;
    }
    clicked
}

pub struct Window<'a>(&'a mut App);

impl eframe::App for Window<'_> {
    fn logic(&mut self, ctx: &Context, _: &mut eframe::Frame) {
        self.0.tick(Some(ctx));
    }
    fn ui(&mut self, ui: &mut Ui, _: &mut eframe::Frame) {
        if !self.0.minimized && !self.0.hidden {
            self.0.draw(ui)
        }
    }
}

impl App {
    fn draw(&mut self, ui: &mut Ui) {
        let p = Palette::new(ui.visuals().dark_mode);
        let margin = if ui.available_width() < 980. { 16 } else { 24 };
        self.sidebar(ui, p);
        CentralPanel::default()
            .frame(
                Frame::new()
                    .fill(p.bg)
                    .inner_margin(Margin::symmetric(margin, 18)),
            )
            .show(ui, |ui| {
                self.header(ui, p);
                match self.page {
                    0 => {
                        ScrollArea::vertical()
                            .id_salt(("overview", self.scope))
                            .auto_shrink([false, false])
                            .show(ui, |ui| self.overview(ui, p));
                    }
                    1 => self.connections(ui, p),
                    2..=5 => self.ranking(ui, p),
                    6 => self.subscriptions(ui, p),
                    _ => self.settings(ui, p),
                }
            });
        if self.dirty {
            ui.ctx().request_repaint();
        }
    }
}

#[cfg(test)]
fn offline_app() -> App {
    use std::sync::mpsc;
    let stub = Desktop {
        #[cfg(windows)]
        signal: 0,
        send: mpsc::channel().0,
        events: mpsc::channel().1,
        worker: None,
    };
    let db = Db::open(std::path::Path::new(":memory:")).unwrap();
    App::with_services(
        PathBuf::from(":memory:"),
        db,
        Config::default(),
        Engine::offline(),
        stub,
        false,
    )
}

#[test]
fn render_light_dark_windows() {
    let ctx = Context::default();
    let mut app = offline_app();
    let _ = app.open(&ctx);
    for (pref, size) in [(1, vec2(1180., 754.)), (2, vec2(834., 575.))] {
        theme(&ctx, pref);
        for page in 0..14 {
            app.nav(page.min(7));
            app.selected_set = page.saturating_sub(7);
            app.refresh().unwrap();
            let input = RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size)),
                ..Default::default()
            };
            let mut output = ctx.run_ui(input, |ui| app.draw(ui));
            output.textures_delta.clear();
            assert_eq!(ctx.theme() == Theme::Dark, pref == 2);
            let mesh = ctx.tessellate(output.shapes, output.pixels_per_point);
            assert!(!mesh.is_empty());
            assert!(mesh.iter().all(|v| v.clip_rect.is_finite()));
        }
    }
}

#[test]
fn reports_switch_filters_and_clear_linked_rows() {
    let mut app = offline_app();
    let day = Local::now().date_naive();
    let mut data = FrameData::default();
    data.totals[1].down = 123;
    data.rows.push(Row {
        id: "a".into(),
        scope: 1,
        host: "api.example.org".into(),
        app: "A".into(),
        flow: data.totals[1],
        ..Default::default()
    });
    app.db.record(&data, day, now(), &app.cfg, true).unwrap();
    app.nav(3);
    app.refresh().unwrap();
    assert_eq!(app.report[0].0, "example.org");
    app.domain = app.report[0].0.clone();
    app.refresh().unwrap();
    assert_eq!(app.report[0].0, "api.example.org");
    app.related = app.report[0].0.clone();
    app.refresh().unwrap();
    assert_eq!(app.report[0].0, "A");
    app.scope = 2;
    app.refresh().unwrap();
    assert!(app.report.is_empty());
    app.scope = 1;
    app.worker
        .settings
        .lock()
        .unwrap()
        .2
        .add(&data, day, now(), &app.cfg, false);
    app.clear_records(2).unwrap();
    app.refresh().unwrap();
    assert!(app.report.is_empty());
    app.nav(2);
    app.refresh().unwrap();
    assert_eq!(app.report[0].1.total(), 246);
}

#[cfg(windows)]
#[test]
fn closing_releases_view_and_reopen_flushes_pending_totals() {
    let mut app = offline_app();
    let ctx = Context::default();
    let _ = app.open(&ctx);
    let mut raw = RawInput::default();
    raw.viewports
        .get_mut(&ViewportId::ROOT)
        .unwrap()
        .events
        .push(ViewportEvent::Close);
    let _ = ctx.run_logic(&raw, |ctx| app.tick(Some(ctx)));
    assert!(app.release_window());
    assert!(app.logo.is_none());
    let mut data = FrameData::default();
    data.totals[1].up = 7;
    app.worker.settings.lock().unwrap().2.add(
        &data,
        Local::now().date_naive(),
        now(),
        &app.cfg,
        false,
    );
    app.show_window(None);
    let ctx = Context::default();
    let _ = app.open(&ctx);
    app.refresh().unwrap();
    assert_eq!(app.cache.totals[0].unwrap().up, 7);
    app.cfg.background = false;
    let _ = ctx.run_logic(&raw, |ctx| app.tick(Some(ctx)));
    assert!(!app.release_window());
}

#[test]
fn live_rank_refresh_replaces_today_and_clears_old_scope() {
    let mut app = offline_app();
    let today = Local::now().date_naive();
    let yesterday = today.pred_opt().unwrap();
    let data = FrameData {
        rows: vec![Row {
            scope: 1,
            app: "Browser".into(),
            host: "host.example.org".into(),
            flow: Flow { down: 99, up: 1 },
            ..Default::default()
        }],
        ..Default::default()
    };
    app.db
        .record(&data, yesterday, now() - 86400, &app.cfg, true)
        .unwrap();
    app.nav(2);
    app.period = 3;
    app.refresh().unwrap();
    assert_eq!(app.report[0].1.total(), 100);
    app.db.record(&data, today, now(), &app.cfg, true).unwrap();
    app.dirty = false;
    for tick in [5, 10] {
        app.tick = tick;
        app.refresh().unwrap();
        assert_eq!(app.report[0].1.total(), 200);
    }
    app.scope = 2;
    app.dirty = true;
    app.refresh().unwrap();
    assert!(app.report.is_empty() && app.past.is_empty());
    app.nav(3);
    app.scope = 1;
    app.period = 3;
    app.refresh().unwrap();
    assert_eq!(app.report[0].0, "example.org");
    assert_eq!(app.report[0].1.total(), 200);
    app.release_window();
    assert!(app.past.is_empty());
}

#[test]
fn settings_auto_save_and_retention_confirmation() {
    let ctx = Context::default();
    let mut app = offline_app();
    let _ = app.open(&ctx);

    // 1. Invalid endpoint draft does not block auto-saving other settings.
    app.endpoint_draft = "not-a-valid-endpoint".into();
    let mut next = app.edit.clone();
    next.theme = 2;
    next.background = false;
    next.float_pos = Some([1200, 48]);
    assert!(app.apply_config(Some(&ctx), next, None, "已自动保存"));
    assert_eq!(app.cfg.theme, 2);
    assert!(!app.cfg.background);
    assert_eq!(app.cfg.float_pos, Some([1200, 48]));
    assert_eq!(app.db.load().unwrap().float_pos, Some([1200, 48]));
    assert!(app.saved_at.is_some());

    // 2. Valid endpoint commits and persists cleanly.
    app.endpoint_draft = "127.0.0.1:9099".into();
    app.commit_endpoint_draft(Some(&ctx));
    assert_eq!(app.cfg.endpoint, "127.0.0.1:9099");
    assert_eq!(app.db.load().unwrap().endpoint, "127.0.0.1:9099");

    // 3. Extending retention auto-saves immediately without confirmation.
    let mut extended = app.cfg.days;
    extended[5] = 7;
    app.apply_retention_change(&ctx, extended);
    assert!(app.confirm.is_none());
    assert_eq!(app.cfg.days[5], 7);

    // 4. Shortening retention triggers confirmation modal and preserves old config until confirmed.
    let mut shortened = app.cfg.days;
    shortened[2] = 7;
    app.apply_retention_change(&ctx, shortened);
    assert_eq!(app.confirm, Some(6));
    assert_eq!(app.pending_days, Some(shortened));
    assert_eq!(app.cfg.days[2], 90);
    assert_eq!(display_app_name("Chrome.exe"), "Chrome");
    assert_eq!(display_app_name("未知应用"), "未知应用");

    // 5. Window size memory, DB compaction, and floating lock persist cleanly.
    app.last_window_size = Some([1320.4, 840.2]);
    app.save_window_size();
    assert_eq!(app.saved_window_size(), [1320., 840.]);
    assert_eq!(app.db.load().unwrap().window_size, Some([1320., 840.]));
    let mut locked = app.edit.clone();
    locked.float_locked = true;
    assert!(app.apply_config(Some(&ctx), locked, None, "已自动保存"));
    assert!(app.db.load().unwrap().float_locked);
    app.compact_db().unwrap();
}

#[cfg(windows)]
#[test]
fn startup_flag_starts_hidden() {
    use std::sync::mpsc;
    let stub = Desktop {
        signal: 0,
        send: mpsc::channel().0,
        events: mpsc::channel().1,
        worker: None,
    };
    let db = Db::open(std::path::Path::new(":memory:")).unwrap();
    let app = App::with_services(
        PathBuf::from(":memory:"),
        db,
        Config::default(),
        Engine::offline(),
        stub,
        true,
    );
    assert!(app.hidden);
}
