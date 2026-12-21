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
const GLYPHS: [&str; 8] = [
    "\u{E9D2}", "\u{E71B}", "\u{ECAA}", "\u{E774}", "\u{E968}", "\u{E81C}", "\u{E8A4}", "\u{E713}",
];

#[derive(Default)]
struct Overview {
    totals: [Option<Flow>; 4],
    proxy: [Option<Flow>; 4],
    apps: Ranking,
    sites: Ranking,
    points: Vec<(i64, Flow)>,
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
    archive: Vec<Row>,
    counts: [u64; 6],
    dirty: bool,
    hidden: bool,
    quit: bool,
    first: bool,
    error: String,
    notice: String,
    shell_error: String,
    last_key: String,
    logo: TextureHandle,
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
    pub fn new(ctx: &Context, path: PathBuf, db: Db, cfg: Config) -> Self {
        let worker = Engine::start(ctx.clone(), path.clone(), cfg.clone());
        let desktop = Desktop::start(ctx.clone());
        Self::with_services(ctx, path, db, cfg, worker, desktop)
    }
    fn with_services(
        ctx: &Context,
        path: PathBuf,
        db: Db,
        cfg: Config,
        worker: Engine,
        desktop: Desktop,
    ) -> Self {
        fonts(ctx);
        theme(ctx, cfg.theme);
        let day = Local::now().date_naive();
        let logo = ctx.load_texture(
            "ClashFlux",
            ColorImage::from_rgba_unmultiplied([128, 128], &crate::desktop::logo(128)),
            TextureOptions::LINEAR,
        );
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
            archive: vec![],
            counts: [0; 6],
            dirty: true,
            hidden: false,
            quit: false,
            first: true,
            error: String::new(),
            notice: String::new(),
            shell_error: String::new(),
            last_key: String::new(),
            logo,
        }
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
        let daily = self.db.usage(1, 0, starts(day)[3], day, "")?;
        self.cache.proxy = store::periods(&daily, day);
        if self.page == 0 && !self.hidden {
            let all = if self.scope == 1 {
                daily
            } else {
                self.db.usage(self.scope, 0, starts(day)[3], day, "")?
            };
            self.cache.totals = store::periods(&all, day);
            self.cache.first = all.last().map(|v| v.0.clone()).unwrap_or_default();
            self.cache.last = all.first().map(|v| v.0.clone()).unwrap_or_default();
            if self.scope != 0 {
                self.cache.apps = self.db.usage(self.scope, 1, day, day, "")?;
                self.cache.sites = merge_domains(self.db.usage(self.scope, 2, day, day, "")?);
            }
            let from = now() - 60 * self.minutes;
            let mut points = self.db.trend(self.scope, from)?;
            let state = self.worker.state.lock().unwrap();
            let live = state
                .rates
                .iter()
                .filter(|v| v.0 >= from)
                .filter_map(|v| Some((v.0, v.1[self.scope]?)))
                .collect::<Vec<_>>();
            if let Some(v) = live.first() {
                points.retain(|x| x.0 < v.0)
            }
            points.extend(live);
            self.cache.points = points;
        }
        if self.hidden {
            return Ok(());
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
                let mut list = self.db.usage(self.scope, kind, a, b, &self.related)?;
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
    fn show_window(&mut self, ctx: &Context) {
        self.hidden = false;
        self.dirty = true;
        ctx.send_viewport_cmd(ViewportCommand::Visible(true));
        ctx.send_viewport_cmd(ViewportCommand::Minimized(false));
        ctx.send_viewport_cmd(ViewportCommand::Focus);
    }
    fn tick(&mut self, ctx: &Context) {
        while let Ok(event) = self.desktop.events.try_recv() {
            match event {
                Action::Show => self.show_window(ctx),
                Action::Quit => {
                    self.quit = true;
                    ctx.send_viewport_cmd(ViewportCommand::Close);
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
        let requested = ctx.input(|i| i.viewport().close_requested());
        if !self.quit
            && cfg!(windows)
            && ((requested && self.cfg.background) || (self.first && self.cfg.hidden))
        {
            if requested {
                ctx.send_viewport_cmd(ViewportCommand::CancelClose);
            }
            self.hidden = true;
            ctx.send_viewport_cmd(ViewportCommand::Visible(false));
        }
        self.first = false;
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
        if tick != self.tick || self.dirty {
            self.tick = tick;
            self.dirty = false;
            let signal = self.path.with_file_name("activate");
            if signal.exists() && std::fs::remove_file(signal).is_ok() {
                self.show_window(ctx);
            }
            if let Err(e) = self.refresh() {
                self.error = e.to_string();
            }
            let mut s = self.worker.state.lock().unwrap();
            let _ = self.desktop.send.send(Some(Display {
                config: self.cfg.clone(),
                rates: s.data.rates,
                totals: self.cache.proxy,
                left: s.subs.iter().find(|v| v.active).and_then(Sub::left),
                notices: std::mem::take(&mut s.notices),
            }));
        }
    }
    fn sidebar(&mut self, ui: &mut Ui, p: Palette) {
        let w = if ui.available_width() > 1000. {
            205.
        } else {
            169.
        };
        Panel::left("rail")
            .exact_size(w)
            .resizable(false)
            .show_separator_line(false)
            .frame(
                Frame::new()
                    .fill(p.rail)
                    .inner_margin(Margin::symmetric(12, 17)),
            )
            .show(ui, |ui| {
                let (head, _) =
                    ui.allocate_exact_size(vec2(ui.available_width(), 58.), Sense::hover());
                let l = head.left() + 2.;
                let y = head.center().y;
                ui.painter().image(
                    self.logo.id(),
                    Rect::from_center_size(pos2(l + 20., y), Vec2::splat(46.)),
                    Rect::from_min_max(Pos2::ZERO, pos2(1., 1.)),
                    Color32::WHITE,
                );
                left(
                    ui.painter(),
                    pos2(l + 47., y),
                    "ClashFlux",
                    font(if w > 180. { 23. } else { 20. }),
                    p.text,
                );
                ui.add_space(14.);
                for i in 0..7 {
                    if self.nav_item(ui, p, i) {
                        self.nav(i);
                    }
                }
                let h = ui.available_height();
                if h > 136. {
                    ui.add_space(h - 136.);
                    let (r, rsp) =
                        ui.allocate_exact_size(vec2(ui.available_width(), 78.), Sense::click());
                    if rsp.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                        self.nav(6)
                    }
                    let a = r.left_top() + vec2(9., 10.);
                    let state = self.worker.state.lock().unwrap();
                    let sub = state.subs.iter().find(|s| s.active);
                    left(ui.painter(), a, "当前套餐", font(14.), p.text);
                    if let Some(s) = sub
                        && s.total != 0
                    {
                        let ratio = s.used as f32 / s.total as f32;
                        right(
                            ui.painter(),
                            pos2(r.right() - 8., a.y),
                            format!("{:.0}%", ratio * 100.),
                            12.,
                            p.sub,
                        );
                        left(
                            ui.painter(),
                            a + vec2(0., 26.),
                            format!("{} / {}", bytes(s.used), bytes(s.total)),
                            FontId::proportional(12.5),
                            p.text,
                        );
                        progress(
                            ui.painter(),
                            Rect::from_min_size(a + vec2(0., 47.), vec2(r.width() - 18., 6.)),
                            ratio,
                            p,
                        );
                    } else {
                        left(
                            ui.painter(),
                            a + vec2(0., 27.),
                            "暂无套餐用量",
                            FontId::proportional(13.),
                            p.sub,
                        );
                    }
                }
                ui.separator();
                if self.nav_item(ui, p, 7) {
                    self.nav(7)
                }
            });
    }
    fn nav_item(&self, ui: &mut Ui, p: Palette, i: usize) -> bool {
        let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 41.), Sense::click());
        let active = i == self.page;
        if active || resp.hovered() {
            ui.painter()
                .rect_filled(r, 9, if active { p.selected } else { p.edge });
        }
        let c = if active { p.blue } else { p.text };
        let icon = if cfg!(windows) {
            GLYPHS[i]
        } else {
            ["≋", "↔", "▣", "◎", "◇", "◷", "□", "⚙"][i]
        };
        left(
            ui.painter(),
            r.left_center() + vec2(14., 0.),
            icon,
            FontId::new(18., FontFamily::Name("mdl".into())),
            c,
        );
        left(
            ui.painter(),
            r.left_center() + vec2(46., 0.),
            PAGES[i],
            if active {
                font(16.)
            } else {
                FontId::proportional(16.)
            },
            c,
        );
        resp.on_hover_cursor(CursorIcon::PointingHand).clicked()
    }
    fn header(&mut self, ui: &mut Ui, p: Palette) {
        let (status, tick, err, transport) = {
            let s = self.worker.state.lock().unwrap();
            (
                s.status.clone(),
                s.tick,
                s.db_error.clone(),
                s.transport.clone(),
            )
        };
        ui.horizontal(|ui| {
            ui.label(rich(PAGES[self.page], 25.));
            ui.add_space(6.);
            let ok = status.is_empty() && tick > 0;
            let (r, _) = ui.allocate_exact_size(Vec2::splat(10.), Sense::hover());
            ui.painter()
                .circle_filled(r.center(), 4.5, if ok { GREEN } else { WARN });
            let label = if ok {
                "Mihomo 已连接"
            } else if tick == 0 {
                "正在连接"
            } else {
                "正在重连"
            };
            let resp = ui
                .add(Label::new(RichText::new(label).size(13.).color(p.sub)).sense(Sense::click()))
                .on_hover_text(if ok { transport } else { status.clone() });
            if resp.clicked() {
                self.nav(7);
                self.selected_set = 1;
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if self.page == 0 || self.page == 5 {
                    segment(ui, p, &mut self.scope, &SCOPES, 61.);
                } else if (1..=3).contains(&self.page) {
                    let mut v = self.scope.saturating_sub(1);
                    segment(ui, p, &mut v, &SCOPES[1..], 68.);
                    self.scope = v + 1;
                }
            });
        });
        ui.add_space(4.);
        ui.separator();
        for msg in [&err, &self.error, &self.shell_error] {
            if !msg.is_empty() {
                ui.colored_label(WARN, msg);
            }
        }
        if !self.notice.is_empty() {
            ui.colored_label(p.green, &self.notice);
        }
        if !status.is_empty() && self.scope > 0 && self.page == 0 {
            ui.colored_label(WARN, format!("{status}  ·  点击上方连接状态进入设置"));
        }
    }
    fn overview(&mut self, ui: &mut Ui, p: Palette) {
        let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 78.), Sense::hover());
        let wide = r.width() > 820.;
        for (i, label) in PERIODS.iter().enumerate() {
            let x = r.left() + r.width() * i as f32 / 4.;
            if i > 0 {
                ui.painter()
                    .vline(x, r.shrink(10.).y_range(), Stroke::new(1., p.edge));
            }
            let x = x + if i == 0 { 6. } else { 17. };
            left(
                ui.painter(),
                pos2(x, r.top() + 15.),
                label,
                FontId::proportional(15.),
                p.sub,
            );
            metric(
                ui,
                pos2(x, r.top() + 49.),
                self.cache.totals[i],
                if wide { 27. } else { 22. },
                p,
            );
            let rect =
                Rect::from_min_size(pos2(x, r.top()), vec2(r.width() / 4. - 16., r.height()));
            let mut tip = sum_label(self.cache.totals[i]);
            if !self.cache.first.is_empty() {
                tip.push_str(&format!(
                    "\n现有记录  {} 至 {}",
                    self.cache.first, self.cache.last
                ));
            }
            if ui
                .interact(rect, ui.scope_id().with(("period", i)), Sense::click())
                .on_hover_cursor(CursorIcon::PointingHand)
                .on_hover_text(tip)
                .clicked()
            {
                self.nav(5);
                self.period = i;
            }
        }
        let rates = self.worker.state.lock().unwrap().data.rates[self.scope];
        let available = ui.available_height();
        let h = if self.scope == 0 {
            (available - 150.).clamp(190., 480.)
        } else {
            (available - 335.).clamp(145., 395.)
        };
        box_frame(p).show(ui, |ui| {
            let (title, _) =
                ui.allocate_exact_size(vec2(ui.available_width(), 38.), Sense::hover());
            for (i, (label, c)) in [("↓  下载", p.blue), ("↑  上传", p.green)]
                .into_iter()
                .enumerate()
            {
                let at = title.left_center() + vec2(i as f32 * if wide { 228. } else { 196. }, 0.);
                left(ui.painter(), at, label, font(15.), c);
                let v = rates
                    .map(|f| speed(if i == 0 { f.down } else { f.up }))
                    .unwrap_or_else(|| "—".into());
                let (num, unit) = v.split_once(' ').unwrap_or((&v, ""));
                let rect = left(ui.painter(), at + vec2(60., 0.), num, font(22.), p.text);
                left(
                    ui.painter(),
                    rect.right_center() + vec2(4., 2.),
                    unit,
                    FontId::proportional(13.),
                    p.sub,
                );
            }
            let rect = Rect::from_min_size(title.right_top() - vec2(123., 0.), vec2(123., 36.));
            ui.scope_builder(UiBuilder::new().max_rect(rect), |ui| {
                ComboBox::from_id_salt("time")
                    .width(120.)
                    .selected_text(format!("近 {} 分钟", self.minutes))
                    .show_ui(ui, |ui| {
                        for n in [15, 30, 60] {
                            ui.selectable_value(&mut self.minutes, n, format!("近 {n} 分钟"));
                        }
                    });
            });
            curve(ui, p, &self.cache.points, self.minutes, now(), h);
        });
        ui.add_space(6.);
        if self.scope == 0 {
            let s = self.worker.state.lock().unwrap();
            ui.label(format!(
                "当前网卡    {}",
                if s.adapter.is_empty() {
                    "未连接"
                } else {
                    &s.adapter
                }
            ));
            ui.colored_label(
                p.sub,
                "网卡统计覆盖所选接口。切换到代理或直连即可查看 Clash 应用与网站排行。",
            );
        } else if ui.available_width() > 730. {
            ui.columns(2, |cols| {
                self.top(&mut cols[0], p, 2);
                self.top(&mut cols[1], p, 3);
            });
        } else {
            self.top(ui, p, 2);
            self.top(ui, p, 3);
        }
    }
    fn top(&mut self, ui: &mut Ui, p: Palette, page: usize) {
        let mut selected = None;
        let rows = if page == 2 {
            &self.cache.apps
        } else {
            &self.cache.sites
        };
        box_frame(p).show(ui, |ui| {
            let (head, resp) =
                ui.allocate_exact_size(vec2(ui.available_width(), 25.), Sense::click());
            left(
                ui.painter(),
                head.left_center(),
                if page == 2 {
                    "应用排行"
                } else {
                    "网站排行"
                },
                font(17.),
                p.text,
            );
            right(ui.painter(), head.right_center(), "今日   ›", 14., p.sub);
            if resp.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                selected = Some(String::new())
            }
            for i in 0..4 {
                let (r, rsp) =
                    ui.allocate_exact_size(vec2(ui.available_width(), 31.), Sense::click());
                if let Some((name, f)) = rows.get(i) {
                    if rsp.hovered() {
                        ui.painter().rect_filled(r.expand(3.), 5, p.rail);
                    }
                    badge(ui.painter(), r.left_center() + vec2(12., 0.), name);
                    let x = r.left() + r.width() * 0.46;
                    let clip = Rect::from_min_max(r.left_top(), pos2(x - 4., r.bottom()));
                    left(
                        &ui.painter().with_clip_rect(clip),
                        r.left_center() + vec2(32., 0.),
                        name,
                        FontId::proportional(14.),
                        p.text,
                    );
                    let ratio = f.total() as f32 / rows[0].1.total().max(1) as f32;
                    progress(
                        ui.painter(),
                        Rect::from_min_max(
                            pos2(x, r.center().y - 3.),
                            pos2(r.right() - 95., r.center().y + 3.),
                        ),
                        ratio,
                        p,
                    );
                    right(
                        ui.painter(),
                        r.right_center(),
                        bytes(f.total()),
                        14.,
                        p.text,
                    );
                    if rsp
                        .on_hover_cursor(CursorIcon::PointingHand)
                        .on_hover_text(format!("{name}\n{}", sum_label(Some(*f))))
                        .clicked()
                    {
                        selected = Some(name.clone());
                    }
                } else if i == 1 && rows.is_empty() {
                    ui.painter().text(
                        r.center(),
                        Align2::CENTER_CENTER,
                        "今日暂无记录",
                        FontId::proportional(14.),
                        p.sub,
                    );
                }
            }
        });
        if let Some(item) = selected {
            self.nav(page);
            if page == 3 {
                self.domain = item;
                self.group = true;
            } else {
                self.related = item;
            }
        }
    }
}

impl App {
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
                ui.add(TextEdit::singleline(&mut self.start).desired_width(100.));
                ui.label("至");
                ui.add(TextEdit::singleline(&mut self.end).desired_width(100.));
            }
            if self.range().is_none() {
                ui.colored_label(WARN, "日期需为 YYYY-MM-DD，起始日期不能晚于结束日期");
            }
        });
    }
    fn connections(&mut self, ui: &mut Ui, p: Palette) {
        ui.horizontal_wrapped(|ui| {
            ui.selectable_value(&mut self.archived, false, "当前连接");
            ui.selectable_value(&mut self.archived, true, "连接历史");
            ui.add(
                TextEdit::singleline(&mut self.query)
                    .hint_text("搜索应用、目标、节点、规则")
                    .desired_width(235.),
            );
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
                    && [r.app.as_str(), &r.host, &r.ip, &r.node, &r.rule, &r.net]
                        .iter()
                        .any(|v| v.to_lowercase().contains(&term))
            })
            .collect();
        ui.label(RichText::new(format!("{} 条连接  ·  点击查看详情", rows.len())).color(p.sub));
        if let Some(id) = &self.expanded
            && let Some(r) = rows.iter().find(|v| &v.id == id)
        {
            box_frame(p).show(ui, |ui| {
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
        let widths = [0.18, 0.40, 0.58, 0.72, 0.86, 1.];
        line(ui, p, &labels, &widths, true);
        ScrollArea::vertical()
            .id_salt("connections")
            .auto_shrink([false, false])
            .show_rows(ui, 34., rows.len(), |ui, range| {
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
                        false,
                    );
                    if result
                        .on_hover_text(format!("{}  →  {}\n{}   {}", r.app, r.host, r.node, r.rule))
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
                }
                ui.label(rich(title, 16.));
            });
        }
        if hist {
            ui.horizontal_wrapped(|ui| {
                segment(ui, p, &mut self.granularity, &["按日", "按周", "按月"], 66.);
                ui.colored_label(p.sub, "仅汇总有采样的日期");
            });
            history_bars(ui, p, &self.report);
        } else {
            ui.horizontal_wrapped(|ui| {
                ui.add(
                    TextEdit::singleline(&mut self.query)
                        .hint_text("搜索排行")
                        .desired_width(200.),
                );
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
        if self.report.is_empty() {
            ui.add_space(42.);
            ui.vertical_centered(|ui| {
                ui.colored_label(p.sub, "所选范围暂无记录");
            });
            return;
        }
        let q = self.query.to_lowercase();
        let rows: Vec<_> = self
            .report
            .iter()
            .filter(|v| hist || v.0.to_lowercase().contains(&q))
            .collect();
        let mut sum = Flow::default();
        for r in &rows {
            sum += r.1;
        }
        ui.label(rich(
            format!("{} 项      合计  {}", rows.len(), bytes(sum.total())),
            16.,
        ));
        let cols = [0.40, 0.56, 0.72, 0.89, 1.];
        let first = match self.page {
            2 if self.related.is_empty() => "应用",
            3 if !self.related.is_empty() => "应用",
            4 => "节点",
            5 => "时间",
            _ => "目标",
        };
        line(ui, p, &[first, "下载", "上传", "合计", "占比"], &cols, true);
        let mut select = None;
        ScrollArea::vertical()
            .auto_shrink([false, false])
            .id_salt("list")
            .show_rows(ui, 34., rows.len(), |ui, range| {
                for (name, f) in &rows[range] {
                    let share = format!(
                        "{:.1}%",
                        f.total() as f64 / sum.total().max(1) as f64 * 100.
                    );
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
                        false,
                    );
                    if rsp.on_hover_text(name).clicked() {
                        select = Some(name.clone());
                    }
                }
            });
        if let Some(name) = select
            && self.related.is_empty()
            && matches!(self.page, 2 | 3)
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
            ui.label("暂无可用的订阅信息");
        }
        ScrollArea::vertical().show(ui, |ui| {
            for sub in &st.subs {
                ui.push_id(&sub.uid, |ui| {
                    box_frame(p).show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal_wrapped(|ui| {
                            ui.label(rich(&sub.name, 19.));
                            if sub.active {
                                ui.colored_label(p.green, "当前使用");
                            }
                            ui.colored_label(
                                p.sub,
                                format!("更新于 {}", format_time(sub.updated, "%Y-%m-%d %H:%M")),
                            );
                        });
                        if let Some(left) = sub.left() {
                            let percent = sub.used as f32 / sub.total as f32;
                            ui.label(format!(
                                "已用 {}  /  {}       剩余 {}    ·    {:.1}%",
                                bytes(sub.used),
                                bytes(sub.total),
                                bytes(left),
                                percent * 100.
                            ));
                            let (r, _) = ui.allocate_exact_size(
                                vec2(ui.available_width(), 7.),
                                Sense::hover(),
                            );
                            progress(ui.painter(), r, percent, p);
                        } else {
                            ui.colored_label(p.sub, "暂无套餐用量");
                        }
                        ui.horizontal_wrapped(|ui| {
                            ui.label(format!(
                                "到期日  {}      每月重置日",
                                format_time(sub.expire, "%Y-%m-%d")
                            ));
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
fn line(ui: &mut Ui, p: Palette, labels: &[&str], ends: &[f32], heading: bool) -> Response {
    let (r, rsp) = ui.allocate_exact_size(
        vec2(ui.available_width(), 34.),
        if heading {
            Sense::hover()
        } else {
            Sense::click()
        },
    );
    if heading || rsp.hovered() {
        ui.painter().rect_filled(r, 6, p.rail);
    }
    let mut begin = 0.;
    for (i, (s, end)) in labels.iter().zip(ends).enumerate() {
        let sub = Rect::from_min_max(
            pos2(r.left() + begin * r.width() + 6., r.top()),
            pos2(r.left() + end * r.width() - 4., r.bottom()),
        );
        let painter = ui.painter().with_clip_rect(sub.intersect(ui.clip_rect()));
        if i >= ends.len() - if ends.len() == 6 { 3 } else { 4 } {
            right(
                &painter,
                sub.right_center(),
                s,
                if heading { 13. } else { 13.5 },
                if heading { p.sub } else { p.text },
            );
        } else {
            left(
                &painter,
                sub.left_center(),
                s,
                FontId::proportional(14.),
                if heading { p.sub } else { p.text },
            );
        }
        begin = *end;
    }
    rsp
}
impl eframe::App for App {
    fn logic(&mut self, ctx: &Context, _: &mut eframe::Frame) {
        self.tick(ctx);
    }
    fn ui(&mut self, ui: &mut Ui, _: &mut eframe::Frame) {
        self.draw(ui)
    }
}
impl App {
    fn draw(&mut self, ui: &mut Ui) {
        let p = Palette::new(ui.visuals().dark_mode);
        self.sidebar(ui, p);
        CentralPanel::default()
            .frame(
                Frame::new()
                    .fill(p.bg)
                    .inner_margin(Margin::symmetric(24, 18)),
            )
            .show(ui, |ui| {
                self.header(ui, p);
                match self.page {
                    0 => {
                        ScrollArea::vertical()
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

#[test]
fn render_light_dark_windows() {
    use std::sync::mpsc;
    let ctx = Context::default();
    let stub = Desktop {
        send: mpsc::channel().0,
        events: mpsc::channel().1,
        worker: None,
    };
    let db = Db::open(std::path::Path::new(":memory:")).unwrap();
    let mut app = App::with_services(
        &ctx,
        PathBuf::from(":memory:"),
        db,
        Config::default(),
        Engine::offline(),
        stub,
    );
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
