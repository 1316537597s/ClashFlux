use super::*;

impl App {
    pub(super) fn sidebar(&mut self, ui: &mut Ui, p: Palette) {
        let compact = ui.available_width() < 1000.;
        let width = if compact { 174. } else { 208. };
        let short = ui.available_height() < 640.;
        Panel::left("rail")
            .exact_size(width)
            .resizable(false)
            .show_separator_line(false)
            .frame(
                Frame::new()
                    .fill(p.rail)
                    .inner_margin(Margin::symmetric(12, 14)),
            )
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = if short { 3. } else { 5. };
                let (r, _) = ui.allocate_exact_size(
                    vec2(ui.available_width(), if short { 50. } else { 60. }),
                    Sense::hover(),
                );
                let center = r.left_center() + vec2(if compact { 21. } else { 30. }, 0.);
                if let Some(logo) = &self.logo {
                    ui.painter().image(
                        logo.id(),
                        Rect::from_center_size(
                            center,
                            Vec2::splat(if compact { 42. } else { 48. }),
                        ),
                        Rect::from_min_max(Pos2::ZERO, pos2(1., 1.)),
                        Color32::WHITE,
                    );
                }
                left(
                    ui.painter(),
                    center + vec2(if compact { 24. } else { 28. }, 0.),
                    "ClashFlux",
                    font(if compact { 20. } else { 23. }),
                    p.text,
                );
                ui.add_space(if short { 7. } else { 16. });
                let item_h = if short { 39. } else { 44. };
                for i in 0..7 {
                    if self.nav_item(ui, p, i, item_h) {
                        self.nav(i);
                    }
                }
                let free = ui.available_height() - item_h - 2. * ui.spacing().item_spacing.y - 1.;
                let quota_height = if short { 73. } else { 88. };
                ui.add_space((free - quota_height - ui.spacing().item_spacing.y).max(0.));
                if free >= quota_height {
                    let (r, rsp) = ui.allocate_exact_size(
                        vec2(ui.available_width(), quota_height),
                        Sense::click(),
                    );
                    if rsp.hovered() || rsp.has_focus() {
                        ui.painter().rect_filled(r, 9, p.selected);
                    }
                    if rsp.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                        self.nav(6);
                    }
                    let state = self.worker.state.lock().unwrap();
                    let sub = state.subs.iter().find(|s| s.active);
                    let at = r.left_top() + vec2(10., 16.);
                    left(ui.painter(), at, "当前套餐", font(14.), p.text);
                    if let Some(s) = sub
                        && s.total != 0
                    {
                        let ratio = s.used as f32 / s.total as f32;
                        right(
                            ui.painter(),
                            pos2(r.right() - 10., at.y),
                            format!("{:.0}%", ratio * 100.),
                            13.,
                            p.blue,
                        );
                        let value = format!("{} / {}", bytes(s.used), bytes(s.total));
                        ellipsis(
                            ui.painter(),
                            r.shrink(10.),
                            &value,
                            FontId::proportional(if compact { 12. } else { 14. }),
                            p.text,
                        );
                        progress(
                            ui.painter(),
                            Rect::from_min_size(
                                pos2(at.x, r.bottom() - 18.),
                                vec2(r.width() - 20., 6.),
                            ),
                            ratio,
                            p,
                        );
                    } else {
                        left(
                            ui.painter(),
                            at + vec2(0., 26.),
                            "暂无套餐用量",
                            FontId::proportional(13.),
                            p.sub,
                        );
                    }
                }
                ui.separator();
                if self.nav_item(ui, p, 7, item_h) {
                    self.nav(7);
                }
            });
    }

    fn nav_item(&self, ui: &mut Ui, p: Palette, i: usize, h: f32) -> bool {
        let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), h), Sense::click());
        let active = i == self.page;
        if active || resp.hovered() || resp.has_focus() {
            ui.painter()
                .rect_filled(r, 9, if active { p.selected } else { p.panel });
        }
        if active {
            let marker = Rect::from_center_size(r.left_center() + vec2(2., 0.), vec2(3., 20.));
            ui.painter().rect_filled(marker, 2, p.blue);
        }
        let c = if active { p.blue } else { p.text };
        let center = r.left_center() + vec2(25., 0.);
        nav_icon(ui.painter(), center, i, c);
        left(
            ui.painter(),
            center + vec2(24., 0.),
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

    pub(super) fn header(&mut self, ui: &mut Ui, p: Palette) {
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
            ui.label(rich(PAGES[self.page], 26.));
            let ok = status.is_empty() && tick > 0;
            let label = if ok {
                "Mihomo 已连接"
            } else if tick == 0 {
                "正在连接"
            } else {
                "正在重连"
            };
            let color = if ok { GREEN } else { WARN };
            let (r, resp) =
                ui.allocate_exact_size(vec2(if ok { 127. } else { 90. }, 28.), Sense::click());
            ui.painter().rect_filled(
                r,
                14,
                color.gamma_multiply(if resp.hovered() { 0.19 } else { 0.10 }),
            );
            ui.painter()
                .circle_filled(r.left_center() + vec2(14., 0.), 4., color);
            left(
                ui.painter(),
                r.left_center() + vec2(25., 0.),
                label,
                FontId::proportional(13.),
                p.text,
            );
            if resp
                .on_hover_cursor(CursorIcon::PointingHand)
                .on_hover_text(format!(
                    "{}\n打开 Clash 连接设置",
                    if ok { &transport } else { &status }
                ))
                .clicked()
            {
                self.nav(7);
                self.selected_set = 1;
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if self.page == 0 || self.page == 5 {
                    segment(ui, p, &mut self.scope, &SCOPES, 72.);
                } else if (1..=3).contains(&self.page) {
                    let mut v = self.scope.saturating_sub(1);
                    segment(ui, p, &mut v, &SCOPES[1..], 72.);
                    self.scope = v + 1;
                }
            });
        });
        ui.separator();
        for msg in [&err, &self.error, &self.query_error, &self.shell_error] {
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

    fn totals(&mut self, ui: &mut Ui, p: Palette) {
        let wide = ui.available_width() >= 800.;
        let day = Local::now().date_naive();
        let dates = starts(day);
        let (r, resp) = ui.allocate_exact_size(
            vec2(ui.available_width(), if wide { 82. } else { 72. }),
            Sense::hover(),
        );
        let width = r.width() / 4.;
        for (i, label) in PERIODS.iter().enumerate() {
            let x = r.left() + width * i as f32;
            let cell = Rect::from_min_size(pos2(x, r.top()), vec2(width, r.height()));
            if i > 0 {
                ui.painter()
                    .vline(x, r.shrink(12.).y_range(), Stroke::new(1., p.edge));
            }
            let rsp = ui.interact(cell, resp.id.with(i), Sense::click());
            let x = x + if wide { 20. } else { 12. };
            if rsp.hovered() || rsp.has_focus() {
                ui.painter().rect_filled(cell.shrink(3.), 9, p.rail);
                right(
                    ui.painter(),
                    pos2(cell.right() - 16., cell.top() + 19.),
                    "›",
                    19.,
                    p.blue,
                );
            }
            left(
                ui.painter(),
                pos2(x, r.top() + 18.),
                label,
                FontId::proportional(15.),
                p.sub,
            );
            let flow = self.cache.totals[i];
            let value = flow.map(|f| bytes(f.total())).unwrap_or_else(|| "—".into());
            metric(
                ui,
                pos2(x, r.bottom() - 26.),
                &value,
                if wide { 28. } else { 22. },
                p,
            );
            if rsp
                .on_hover_cursor(CursorIcon::PointingHand)
                .on_hover_ui(|ui| {
                    if i != 3 {
                        ui.label(format!("{} 至 {day}", dates[i]));
                    }
                    ui.label(sum_label(flow));
                    if !self.cache.first.is_empty() {
                        ui.colored_label(
                            p.sub,
                            format!("已存记录  {} 至 {}", self.cache.first, self.cache.last),
                        );
                    }
                    ui.colored_label(p.blue, "点击查看历史统计");
                })
                .clicked()
            {
                self.nav(5);
                self.period = i;
            }
        }
    }

    pub(super) fn overview(&mut self, ui: &mut Ui, p: Palette) {
        self.totals(ui, p);
        let rates = self.worker.state.lock().unwrap().data.rates[self.scope];
        let side_by_side = ui.available_width() >= 740.;
        let row_height = if side_by_side {
            ((ui.available_height() - 325.) / 6.).clamp(39., 48.)
        } else {
            40.
        };
        // 固定排行区四行高度，为网速图保留余下空间。窄屏下两个排行独立换行。
        let footer = if self.scope == 0 {
            74.
        } else {
            4. * row_height + 80.
        };
        let h = (ui.available_height() - footer - 84.).clamp(156., 540.);
        box_frame(p).show(ui, |ui| {
            let (title, _) =
                ui.allocate_exact_size(vec2(ui.available_width(), 36.), Sense::hover());
            let wide = title.width() >= 680.;
            for (i, (label, c)) in [("下载", p.blue), ("上传", p.green)]
                .into_iter()
                .enumerate()
            {
                let at = title.left_center() + vec2(i as f32 * if wide { 243. } else { 216. }, 0.);
                let center = at + vec2(14., 0.);
                let delta = vec2(0., if i == 0 { 9. } else { -9. });
                ui.painter().rect_filled(
                    Rect::from_center_size(center, Vec2::splat(30.)),
                    9,
                    c.gamma_multiply(0.10),
                );
                ui.painter()
                    .arrow(center - delta * 0.8, delta * 1.6, Stroke::new(2., c));
                left(ui.painter(), at + vec2(38., 0.), label, font(15.), p.text);
                let value = rates
                    .map(|f| speed(if i == 0 { f.down } else { f.up }))
                    .unwrap_or_else(|| "—".into());
                metric(
                    ui,
                    at + vec2(79., 0.),
                    &value,
                    if wide { 25. } else { 21. },
                    p,
                );
            }
            let rect = Rect::from_min_size(title.right_top() - vec2(122., 0.), vec2(122., 36.));
            ui.scope_builder(UiBuilder::new().max_rect(rect), |ui| {
                ComboBox::from_id_salt("time")
                    .width(122.)
                    .selected_text(format!("近 {} 分钟", self.minutes))
                    .show_ui(ui, |ui| {
                        for n in [15, 30, 60] {
                            ui.selectable_value(&mut self.minutes, n, format!("近 {n} 分钟"));
                        }
                    });
            });
            curve(
                ui,
                p,
                &self.cache.points,
                self.cache.live_since,
                self.minutes,
                now(),
                h,
            );
        });
        ui.add_space(4.);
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
                "网卡统计覆盖所选接口。切换到代理或直连即可查看应用与网站排行。",
            );
        } else if side_by_side {
            ui.spacing_mut().item_spacing.x = 14.;
            ui.columns(2, |cols| {
                self.top(&mut cols[0], p, 2, row_height);
                self.top(&mut cols[1], p, 3, row_height);
            });
        } else {
            self.top(ui, p, 2, row_height);
            self.top(ui, p, 3, row_height);
        }
    }

    fn top(&mut self, ui: &mut Ui, p: Palette, page: usize, height: f32) {
        let mut selected = None;
        let rows = if page == 2 {
            &self.cache.apps
        } else {
            &self.cache.sites
        };
        box_frame(p)
            .inner_margin(Margin::symmetric(17, 12))
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 0.;
                let (head, resp) =
                    ui.allocate_exact_size(vec2(ui.available_width(), 32.), Sense::click());
                left(
                    ui.painter(),
                    head.left_center(),
                    if page == 2 {
                        "应用排行"
                    } else {
                        "网站排行"
                    },
                    font(18.),
                    p.text,
                );
                right(
                    ui.painter(),
                    head.right_center() - vec2(17., 0.),
                    "今日",
                    14.,
                    if resp.hovered() { p.blue } else { p.sub },
                );
                let c = head.right_center() - vec2(6., 0.);
                ui.painter().add(Shape::line(
                    vec![c + vec2(-2., -5.), c + vec2(3., 0.), c + vec2(-2., 5.)],
                    Stroke::new(1.6, p.sub),
                ));
                if resp.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                    selected = Some(String::new());
                }
                ui.add_space(5.);
                let (body, id) =
                    ui.allocate_exact_size(vec2(ui.available_width(), height * 4.), Sense::hover());
                if rows.is_empty() {
                    let message = if self.cfg.days[page - 1] == 0 {
                        "已关闭记录保存"
                    } else {
                        "今日暂无记录"
                    };
                    ui.painter().text(
                        body.center(),
                        Align2::CENTER_CENTER,
                        message,
                        FontId::proportional(14.),
                        p.sub,
                    );
                }
                for (i, (name, flow)) in rows.iter().take(4).enumerate() {
                    let r = Rect::from_min_size(
                        body.min + vec2(0., i as f32 * height),
                        vec2(body.width(), height),
                    );
                    let rsp = ui.interact(r, id.id.with(name), Sense::click());
                    if i > 0 {
                        ui.painter().hline(
                            r.left() + 35. ..=r.right(),
                            r.top(),
                            Stroke::new(1., p.edge.gamma_multiply(0.65)),
                        );
                    }
                    if rsp.hovered() || rsp.has_focus() {
                        ui.painter()
                            .rect_filled(r.expand2(vec2(7., -1.)), 7, p.rail);
                    }
                    badge(ui, r.left_center() + vec2(13., 0.), name, page == 3);
                    let x = r.left() + r.width() * 0.48;
                    let text =
                        Rect::from_min_max(r.left_top() + vec2(37., 0.), pos2(x - 10., r.bottom()));
                    ellipsis(ui.painter(), text, name, FontId::proportional(15.5), p.text);
                    let ratio = flow.total() as f32 / rows[0].1.total().max(1) as f32;
                    let bar = Rect::from_min_max(
                        pos2(x, r.center().y - 3.),
                        pos2(r.right() - 90., r.center().y + 3.),
                    );
                    progress(ui.painter(), bar, ratio, p);
                    right(
                        ui.painter(),
                        r.right_center(),
                        bytes(flow.total()),
                        15.5,
                        p.text,
                    );
                    if rsp
                        .on_hover_cursor(CursorIcon::PointingHand)
                        .on_hover_ui(|ui| {
                            ui.label(name);
                            ui.label(sum_label(Some(*flow)));
                        })
                        .clicked()
                    {
                        selected = Some(name.clone());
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
