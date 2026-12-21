use crate::{
    charts::*,
    desktop::{Action, Desktop, Display},
    engine::Engine,
    model::*,
    store::{self, Db, Ranking},
};
use chrono::{Datelike, Local, NaiveDate};
use eframe::egui::*;
use std::path::PathBuf;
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
    secret: String,
    forget: bool,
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
    ) -> anyhow::Result<Self> {
        let worker = Engine::start(wake.clone(), path.clone(), cfg.clone())?;
        let desktop = Desktop::start(wake);
        Ok(Self::with_services(path, db, cfg, worker, desktop))
    }
    fn clear_records(&mut self, i: usize) -> anyhow::Result<()> {
        let mut guard = self.worker.settings.lock().unwrap();
        guard.2.flush(&mut self.db)?;
        self.db.clear(i)
    }
    fn with_services(path: PathBuf, db: Db, cfg: Config, worker: Engine, desktop: Desktop) -> Self {
        let day = Local::now().date_naive();
        let hidden = cfg!(windows) && cfg.hidden;
        Self {
            worker,
            desktop,
            db,
            path,
            edit: cfg.clone(),
            cfg,
            secret: String::new(),
            forget: false,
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
        self.page = page;
        self.related.clear();
        self.domain.clear();
        self.query.clear();
        self.expanded = None;
        self.period = if page == 5 { 2 } else { 0 };
        self.archived = false;
        self.dirty = true;
        self.notice.clear();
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
                *points = self.db.trend(self.scope, from)?
            }
            let state = self.worker.state.lock().unwrap();
            // Remove the overlapping minute completely, including its partially recorded first seconds.
            self.cache.live_since = state.rates.front().map(|s| s.0);
            points.retain(|x| {
                x.0 >= from && self.cache.live_since.is_none_or(|first| x.0 + 60 <= first)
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
                    // In a live report only today changes. A new filter, cleanup,
                    // settings change or midnight invalidates the closed days.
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
            }
        }
        if let Some(ctx) = ctx {
            if ctx.input(|i| i.viewport().close_requested()) {
                self.hidden = !self.quit && cfg!(windows) && self.cfg.background;
                return;
            }
            let minimized = ctx.input(|i| i.viewport().minimized == Some(true));
            if self.minimized != minimized {
                self.minimized = minimized;
                self.dirty = true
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
            // Throttle retries to new data, including on persistent read errors.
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
            self.desktop.update(Some(Display {
                tick: s.tick,
                config: self.cfg.clone(),
                rates: s.data.rates,
                totals: self.cache.proxy,
                left: s.subs.iter().find(|v| v.active).and_then(Sub::left),
                notices: std::mem::take(&mut s.notices),
            }));
        }
    }
    fn range_picker(&mut self, ui: &mut Ui, p: Palette) {
        ui.horizontal_wrapped(|ui| {
            segment(
                ui,
                p,
                &mut self.period,
                &["今日", "本周", "本月", "全部", "自定义"],
                66.,
            );
            if self.period == 4 {
                ui.add(
                    TextEdit::singleline(&mut self.start)
                        .desired_width(95.)
                        .hint_text("YYYY-MM-DD"),
                );
                ui.label("至");
                ui.add(
                    TextEdit::singleline(&mut self.end)
                        .desired_width(95.)
                        .hint_text("YYYY-MM-DD"),
                );
            } else if let Some((from, to)) = self.range() {
                let dates = match self.period {
                    0 => to.to_string(),
                    3 => "全部已保留记录".into(),
                    _ => format!("{from}  至  {to}"),
                };
                ui.colored_label(p.sub, dates);
            }
            if self.range().is_none() {
                ui.colored_label(WARN, "日期需为 YYYY-MM-DD，起始日期不能晚于结束日期");
            }
        });
    }
    fn connections(&mut self, ui: &mut Ui, p: Palette) {
        ui.horizontal_wrapped(|ui| {
            let mut index = usize::from(self.archived);
            segment(ui, p, &mut index, &["当前连接", "连接历史"], 94.);
            self.archived = index == 1;
            search(ui, &mut self.query, "搜索应用、目标、节点、规则");
        });
        if self.archived {
            self.range_picker(ui, p);
            if self.cfg.days[5] == 0 {
                ui.colored_label(p.sub, "连接历史默认不保存，可在设置 → 数据管理中开启。");
            } else {
                ui.colored_label(p.sub, "显示最近 1000 条历史记录，流量按观测日统计。");
            }
        }
        let s = self.worker.state.lock().unwrap();
        let list = if self.archived {
            &self.archive
        } else {
            &s.data.rows
        };
        let term = self.query.to_lowercase();
        let rows: Vec<_> = list
            .iter()
            .filter(|r| {
                r.scope == self.scope
                    && (term.is_empty()
                        || [r.app.as_str(), &r.host, &r.ip, &r.node, &r.rule, &r.net]
                            .iter()
                            .any(|v| v.to_lowercase().contains(&term)))
            })
            .collect();
        if rows.is_empty() {
            empty_state(
                ui,
                p,
                if !term.is_empty() {
                    "没有匹配的连接"
                } else if self.archived {
                    "所选日期没有连接记录"
                } else {
                    "暂无活动连接"
                },
            );
            return;
        }
        ui.label(RichText::new(format!("{} 条连接  ·  点击查看详情", rows.len())).color(p.sub));
        if let Some(id) = &self.expanded
            && let Some(r) = rows.iter().find(|v| &v.id == id)
        {
            box_frame(p).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(rich(format!("{}   →   {}", r.app, r.host), 16.));
                ui.label(format!(
                    "{}   {}:{}     节点  {}     规则  {}",
                    r.net.to_uppercase(),
                    r.ip,
                    r.port,
                    r.node,
                    r.rule
                ));
                let t = if self.archived { r.seen } else { now() };
                ui.label(format!(
                    "开始  {}    时长  {} 秒    {}",
                    format_time(r.start, "%m-%d %H:%M:%S"),
                    if r.start > 0 { (t - r.start).max(0) } else { 0 },
                    sum_label(Some(r.counter))
                ));
                if self.archived {
                    ui.label(format!("最后活动  {}", format_time(t, "%Y-%m-%d %H:%M:%S")));
                }
            });
        }
        let labels = if self.archived {
            ["应用", "目标", "代理节点", "下载", "上传", "合计"]
        } else {
            ["应用", "目标", "节点", "↓ 下载", "↑ 上传", "累计"]
        };
        let widths = if ui.available_width() < 740. {
            [0.17, 0.38, 0.54, 0.70, 0.86, 1.]
        } else {
            [0.18, 0.43, 0.60, 0.74, 0.88, 1.]
        };
        ui.spacing_mut().item_spacing.y = 1.;
        line(ui, p, &labels, &widths, RowKind::Header);
        ScrollArea::vertical()
            .id_salt(("connections", self.scope, self.archived))
            .auto_shrink([false, false])
            .show_rows(ui, ROW_HEIGHT, rows.len(), |ui, range| {
                for r in &rows[range] {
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
                    let result = line(
                        ui,
                        p,
                        &[&r.app, &r.host, &r.node, &a, &b, &bytes(r.counter.total())],
                        &widths,
                        RowKind::Connection(self.expanded.as_ref() == Some(&r.id)),
                    );
                    if result
                        .on_hover_ui(|ui| {
                            ui.label(format!("{}  →  {}\n{}   {}", r.app, r.host, r.node, r.rule));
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
    }
    fn ranking(&mut self, ui: &mut Ui, p: Palette) {
        self.range_picker(ui, p);
        let hist = self.page == 5;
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
                format!("{}  ·  子域名", self.domain)
            };
            ui.horizontal(|ui| {
                if ui.button("‹  返回").clicked() {
                    if !self.related.is_empty() {
                        self.related.clear()
                    } else {
                        self.domain.clear()
                    }
                    self.query.clear();
                    self.dirty = true;
                }
                ui.add(Label::new(rich(&title, 16.)).truncate())
                    .on_hover_text(title);
            });
        }
        if hist {
            ui.horizontal_wrapped(|ui| {
                segment(ui, p, &mut self.granularity, &["按日", "按周", "按月"], 66.);
                ui.colored_label(p.sub, "仅汇总有采样的日期");
            });
            if self.range().is_some() && !self.report.is_empty() {
                box_frame(p)
                    .inner_margin(Margin::symmetric(14, 9))
                    .show(ui, |ui| {
                        history_bars(ui, p, &self.report);
                    });
            }
        } else {
            ui.horizontal_wrapped(|ui| {
                search(ui, &mut self.query, "搜索排行");
                if self.page == 3 && self.domain.is_empty() && self.related.is_empty() {
                    ui.checkbox(&mut self.group, "合并主域名");
                }
                if self.related.is_empty() && self.page != 4 {
                    ui.colored_label(
                        p.sub,
                        match self.page {
                            2 => "点击应用查看访问的网站",
                            _ if self.group && self.domain.is_empty() => "点击主域名展开明细",
                            _ => "点击网站查看访问的应用",
                        },
                    );
                }
            });
        }
        if !self.related.is_empty() {
            let today = Local::now().date_naive();
            let cutoff =
                store::cutoff(today, self.cfg.days[1]).max(store::cutoff(today, self.cfg.days[2]));
            if self.cfg.days[1..=2].contains(&0) {
                ui.colored_label(p.sub, "已停止保存应用与网站的关联记录");
            } else if self
                .range()
                .is_some_and(|(from, _)| from.to_string() < cutoff)
            {
                ui.colored_label(
                    p.sub,
                    format!("根据当前保留设置，仅保留 {cutoff} 起的关联记录"),
                );
            }
        }
        if self.report.is_empty() || self.range().is_none() {
            empty_state(ui, p, "所选范围暂无记录");
            return;
        }
        let q = self.query.to_lowercase();
        let rows: Vec<_> = self
            .report
            .iter()
            .filter(|v| hist || q.is_empty() || v.0.to_lowercase().contains(&q))
            .collect();
        if rows.is_empty() {
            empty_state(ui, p, "没有匹配的记录");
            return;
        }
        let mut sum = Flow::default();
        for r in &rows {
            sum += r.1;
        }
        ui.horizontal(|ui| {
            ui.label(rich(format!("合计  {}", bytes(sum.total())), 17.));
            ui.colored_label(p.sub, format!("共 {} 项", rows.len()));
        });
        let cols = [0.34, 0.50, 0.66, 0.82, 1.];
        let first = match self.page {
            2 if self.related.is_empty() => "应用",
            3 if !self.related.is_empty() => "应用",
            4 => "节点",
            5 => "时间",
            _ => "目标",
        };
        ui.spacing_mut().item_spacing.y = 1.;
        line(
            ui,
            p,
            &[first, "下载", "上传", "合计", "占比"],
            &cols,
            RowKind::Header,
        );
        let clickable = self.related.is_empty() && matches!(self.page, 2 | 3);
        let mut select = None;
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
            .show_rows(ui, ROW_HEIGHT, rows.len(), |ui, range| {
                for (name, f) in &rows[range] {
                    let ratio = f.total() as f64 / sum.total().max(1) as f64;
                    let share = format!("{:.1}%", ratio * 100.);
                    let rsp = line(
                        ui,
                        p,
                        &[
                            name,
                            &bytes(f.down),
                            &bytes(f.up),
                            &bytes(f.total()),
                            &share,
                        ],
                        &cols,
                        RowKind::Rank {
                            ratio: ratio as f32,
                            badge: (!hist).then_some(first == "目标"),
                            clickable,
                        },
                    );
                    if rsp.on_hover_text(name).clicked() {
                        select = Some(name.clone());
                    }
                }
            });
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
        let st = self.worker.state.lock().unwrap();
        ui.colored_label(p.sub, "读取 Clash Verge 本地缓存，实际用量以服务商为准。");
        if st.stale {
            ui.colored_label(WARN, "未能读取订阅缓存，请检查 Verge 是否已安装。");
        }
        if st.subs.is_empty() {
            empty_state(ui, p, "暂无可用的订阅信息");
        }
        ScrollArea::vertical()
            .id_salt("subscriptions")
            .show(ui, |ui| {
                for sub in &st.subs {
                    ui.push_id(&sub.uid, |ui| {
                        let outline = if sub.active { p.blue } else { p.edge };
                        box_frame(p)
                            .stroke(Stroke::new(1., outline))
                            .show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                ui.horizontal_wrapped(|ui| {
                                    ui.label(rich(&sub.name, 19.));
                                    if sub.active {
                                        Frame::new()
                                            .fill(p.selected)
                                            .corner_radius(6)
                                            .inner_margin(Margin::symmetric(8, 4))
                                            .show(ui, |ui| {
                                                ui.label(
                                                    RichText::new("当前使用")
                                                        .size(13.)
                                                        .color(p.blue),
                                                );
                                            });
                                    }
                                    ui.colored_label(
                                        p.sub,
                                        format!(
                                            "更新于 {}",
                                            format_time(sub.updated, "%Y-%m-%d %H:%M")
                                        ),
                                    );
                                });
                                if let Some(left) = sub.left() {
                                    let percent = sub.used as f32 / sub.total as f32;
                                    ui.horizontal(|ui| {
                                        ui.colored_label(p.sub, "已用");
                                        ui.label(rich(bytes(sub.used), 18.));
                                        ui.colored_label(p.sub, format!("/  {}", bytes(sub.total)));
                                        ui.label(format!("剩余  {}", bytes(left)));
                                        ui.with_layout(
                                            Layout::right_to_left(Align::Center),
                                            |ui| {
                                                ui.colored_label(
                                                    p.blue,
                                                    format!("{:.1}%", percent * 100.),
                                                );
                                            },
                                        );
                                    });
                                    let (r, _) = ui.allocate_exact_size(
                                        vec2(ui.available_width(), 7.),
                                        Sense::hover(),
                                    );
                                    progress(ui.painter(), r, percent, p);
                                } else {
                                    ui.colored_label(p.sub, "暂无套餐用量");
                                }
                                ui.horizontal_wrapped(|ui| {
                                    ui.colored_label(p.sub, "到期日");
                                    ui.label(format_time(sub.expire, "%Y-%m-%d"));
                                    ui.add_space(14.);
                                    ui.colored_label(p.sub, "每月重置日");
                                    let mut v = self.cfg.resets.get(&sub.uid).copied().unwrap_or(0);
                                    let show = |n| {
                                        if n == 0 {
                                            "未设置".into()
                                        } else {
                                            format!("每月 {n} 日")
                                        }
                                    };
                                    ComboBox::from_id_salt("reset")
                                        .selected_text(show(v))
                                        .show_ui(ui, |ui| {
                                            for n in 0..=31 {
                                                ui.selectable_value(&mut v, n, show(n));
                                            }
                                        });
                                    if v != self.cfg.resets.get(&sub.uid).copied().unwrap_or(0) {
                                        self.edit.resets.insert(sub.uid.clone(), v);
                                        self.dirty = true;
                                    }
                                });
                            });
                    });
                }
            });
        drop(st);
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
fn search(ui: &mut Ui, query: &mut String, hint: &str) {
    ui.add(
        TextEdit::singleline(query)
            .margin(Margin::symmetric(10, 7))
            .hint_text(hint)
            .desired_width(215.),
    );
    if !query.is_empty() && ui.small_button("清空").clicked() {
        query.clear();
    }
}

const ROW_HEIGHT: f32 = 41.;
enum RowKind {
    Header,
    Connection(bool),
    Rank {
        ratio: f32,
        badge: Option<bool>,
        clickable: bool,
    },
}
fn line(ui: &mut Ui, p: Palette, labels: &[&str], ends: &[f32], kind: RowKind) -> Response {
    let heading = matches!(kind, RowKind::Header);
    let clickable = matches!(
        kind,
        RowKind::Connection(_)
            | RowKind::Rank {
                clickable: true,
                ..
            }
    );
    let (r, mut rsp) = ui.allocate_exact_size(
        vec2(ui.available_width(), if heading { 35. } else { ROW_HEIGHT }),
        if clickable {
            Sense::click()
        } else {
            Sense::hover()
        },
    );
    if clickable {
        rsp = rsp.on_hover_cursor(CursorIcon::PointingHand);
    }
    let fill = if matches!(kind, RowKind::Connection(true)) {
        p.selected
    } else if heading || rsp.hovered() || rsp.has_focus() {
        p.rail
    } else {
        p.panel
    };
    let painter = ui.painter();
    painter.rect_filled(r, if heading { 7 } else { 3 }, fill);
    let numeric = if ends.len() == 6 { 3 } else { 1 };
    let mut begin = 0.;
    for (i, (s, end)) in labels.iter().zip(ends).enumerate() {
        let mut cell = Rect::from_min_max(
            pos2(r.left() + begin * r.width() + 8., r.top()),
            pos2(r.left() + end * r.width() - 8., r.bottom()),
        );
        let color = if heading {
            match i {
                index if index == numeric => p.blue,
                index if index == numeric + 1 => p.green,
                _ => p.sub,
            }
        } else {
            p.text
        };
        if i >= numeric {
            if i == ends.len() - 1
                && let RowKind::Rank { ratio, .. } = kind
            {
                progress(
                    painter,
                    Rect::from_min_size(
                        cell.left_center() - vec2(0., 2.5),
                        vec2((cell.width() - 57.).max(1.), 5.),
                    ),
                    ratio,
                    p,
                );
            }
            right(
                &painter.with_clip_rect(cell.intersect(ui.clip_rect())),
                cell.right_center(),
                s,
                if heading {
                    13.
                } else if cell.width() < 85. {
                    12.5
                } else {
                    14.
                },
                color,
            );
        } else {
            if i == 0
                && let RowKind::Rank {
                    badge: Some(site), ..
                } = kind
            {
                badge(ui, cell.left_center() + vec2(13., 0.), s, site);
                cell.min.x += 36.;
            }
            ellipsis(
                painter,
                cell,
                s,
                FontId::proportional(if heading { 13. } else { 14. }),
                color,
            );
        }
        begin = *end;
    }
    rsp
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
        let margin = if ui.available_width() < 1000. { 16 } else { 24 };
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
            let output = ctx.run_ui(input, |ui| app.draw(ui));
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
