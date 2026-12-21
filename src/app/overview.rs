use super::*;

impl App {
    pub(super) fn sidebar(&mut self, ui: &mut Ui, p: Palette) {
        let compact = ui.available_width() < 980.;
        let width = if compact { 178. } else { 212. };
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
                let panel_rect = ui.max_rect().expand2(vec2(12., 14.));
                ui.painter().vline(
                    panel_rect.right(),
                    panel_rect.y_range(),
                    Stroke::new(1., p.edge_subtle),
                );

                ui.spacing_mut().item_spacing.y = if short { 3. } else { 4. };
                let (r, _) = ui.allocate_exact_size(
                    vec2(ui.available_width(), if short { 46. } else { 54. }),
                    Sense::hover(),
                );
                let center = r.left_center() + vec2(if compact { 20. } else { 26. }, 0.);
                if let Some(logo) = &self.logo {
                    ui.painter().image(
                        logo.id(),
                        Rect::from_center_size(
                            center,
                            Vec2::splat(if compact { 36. } else { 42. }),
                        ),
                        Rect::from_min_max(Pos2::ZERO, pos2(1., 1.)),
                        Color32::WHITE,
                    );
                }
                left(
                    ui.painter(),
                    center + vec2(if compact { 23. } else { 27. }, 0.),
                    "ClashFlux",
                    font_bold(if compact { 19. } else { 21. }),
                    p.text,
                );
                ui.add_space(if short { 6. } else { 14. });

                let item_h = if short { 37. } else { 41. };
                for i in 0..7 {
                    if self.nav_item(ui, p, i, item_h) {
                        self.nav(i);
                    }
                }

                let bottom_reserve = item_h + 18.;
                let free = ui.available_height() - bottom_reserve;
                let quota_height = if short { 76. } else { 86. };
                ui.add_space((free - quota_height - 10.).max(0.));

                if free >= quota_height + 4. {
                    let (r, rsp) = ui.allocate_exact_size(
                        vec2(ui.available_width(), quota_height),
                        Sense::click(),
                    );
                    let hovered = rsp.hovered() || rsp.has_focus();
                    let border = if hovered {
                        p.blue.gamma_multiply(0.55)
                    } else {
                        p.edge
                    };
                    // Elevated above rail surface in both light and dark themes.
                    let fill = if p.dark {
                        if hovered {
                            rgb(34, 44, 64)
                        } else {
                            rgb(28, 37, 54)
                        }
                    } else if hovered {
                        Color32::WHITE
                    } else {
                        Color32::from_rgba_unmultiplied(255, 255, 255, 224)
                    };
                    ui.painter()
                        .rect(r, 10, fill, Stroke::new(1., border), StrokeKind::Inside);
                    if rsp.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                        self.nav(6);
                    }
                    let state = self.worker.state.lock().unwrap();
                    let sub = state.subs.iter().find(|s| s.active);
                    let at = r.left_top() + vec2(12., 16.);
                    left(ui.painter(), at, "当前套餐", font_medium(12.5), p.sub);
                    if let Some(s) = sub
                        && s.total != 0
                    {
                        let ratio = (s.used as f32 / s.total as f32).clamp(0., 1.);
                        let bar_color = if ratio >= 0.95 {
                            p.danger
                        } else if ratio >= 0.80 {
                            p.warn
                        } else {
                            p.blue
                        };
                        let pct_x = if hovered {
                            right_font(
                                ui.painter(),
                                pos2(r.right() - 10., at.y),
                                "›",
                                font_semibold(14.),
                                p.blue,
                            );
                            r.right() - 22.
                        } else {
                            r.right() - 12.
                        };
                        right_font(
                            ui.painter(),
                            pos2(pct_x, at.y),
                            format!("{:.0}%", ratio * 100.),
                            font_semibold(12.5),
                            bar_color,
                        );
                        // Two-tone used / total typography cleanly centered between title and bar.
                        let mid_y = r.top() + if short { 39. } else { 43. };
                        let used_s = bytes(s.used);
                        let used_r = left(
                            ui.painter(),
                            pos2(at.x, mid_y),
                            &used_s,
                            font_semibold(if compact { 12. } else { 13. }),
                            p.text,
                        );
                        let rem = Rect::from_min_max(
                            pos2(used_r.right() + 4., mid_y - 10.),
                            pos2(r.right() - 10., mid_y + 10.),
                        );
                        if rem.width() > 24. {
                            ellipsis(
                                ui.painter(),
                                rem,
                                &format!("/ {}", bytes(s.total)),
                                font_regular(if compact { 11. } else { 12. }),
                                p.sub,
                            );
                        }
                        progress_colored(
                            ui.painter(),
                            Rect::from_min_size(
                                pos2(at.x, r.bottom() - 15.),
                                vec2(r.width() - 24., 5.5),
                            ),
                            ratio,
                            bar_color,
                            p,
                        );
                    } else {
                        left(
                            ui.painter(),
                            at + vec2(0., 24.),
                            "暂无套餐用量",
                            font_regular(12.5),
                            p.muted,
                        );
                    }
                }

                ui.add_space(6.);
                row_divider(ui, p);
                ui.add_space(6.);
                if self.nav_item(ui, p, 7, item_h) {
                    self.nav(7);
                }
            });
    }

    fn nav_item(&self, ui: &mut Ui, p: Palette, i: usize, h: f32) -> bool {
        let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), h), Sense::click());
        let active = i == self.page;
        if active {
            ui.painter().rect_filled(r, 9, p.selected);
            let marker = Rect::from_center_size(r.left_center() + vec2(4.5, 0.), vec2(3., 16.));
            ui.painter().rect_filled(marker, 1.5, p.blue);
        } else if resp.hovered() || resp.has_focus() {
            ui.painter().rect_filled(r, 9, p.hover);
        }
        let icon_c = if active {
            p.blue
        } else if resp.hovered() {
            p.text
        } else {
            p.sub
        };
        // In dark mode use bright primary text on active pill (>9:1 WCAG contrast).
        let text_c = if active {
            if p.dark { p.text } else { p.blue }
        } else {
            p.text
        };
        let center = r.left_center() + vec2(25., 0.);
        nav_icon(ui.painter(), center, i, icon_c);
        left(
            ui.painter(),
            center + vec2(22., 0.),
            PAGES[i],
            if active {
                font_semibold(14.5)
            } else {
                font_regular(14.5)
            },
            text_c,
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

        // Fixed HEADER_H row guarantees identical vertical divider position across all 8 pages.
        ui.allocate_ui_with_layout(
            vec2(ui.available_width(), HEADER_H),
            Layout::left_to_right(Align::Center),
            |ui| {
                ui.set_min_height(HEADER_H);
                ui.label(rich_bold(PAGES[self.page], 22.));
                ui.add_space(4.);

                let ok = status.is_empty() && tick > 0;
                let label = if ok {
                    "Mihomo 已连接"
                } else if tick == 0 {
                    "正在连接"
                } else {
                    "正在重连"
                };
                let color = if ok { p.green } else { p.warn };
                let text_galley =
                    ui.painter()
                        .layout_no_wrap(label.to_owned(), font_medium(12.), p.text);
                let pill_w = text_galley.size().x + 34.;
                let (r, resp) = ui.allocate_exact_size(vec2(pill_w, 24.), Sense::click());
                ui.painter().rect(
                    r,
                    12,
                    color.gamma_multiply(if resp.hovered() { 0.18 } else { 0.11 }),
                    Stroke::new(1., color.gamma_multiply(0.26)),
                    StrokeKind::Inside,
                );
                let dot_c = r.left_center() + vec2(12., 0.);
                ui.painter()
                    .circle_filled(dot_c, 5.2, color.gamma_multiply(0.24));
                ui.painter().circle_filled(dot_c, 3.0, color);
                ui.painter().galley(
                    pos2(r.left() + 22., r.center().y - text_galley.size().y * 0.5),
                    text_galley,
                    p.text,
                );
                if resp
                    .on_hover_cursor(CursorIcon::PointingHand)
                    .on_hover_text(format!(
                        "{}\n点击进入 Clash 连接设置",
                        if ok { &transport } else { &status }
                    ))
                    .clicked()
                {
                    self.nav(7);
                    self.selected_set = 1;
                }

                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if self.page == 0 || self.page == 5 {
                        segment(ui, p, &mut self.scope, &SCOPES, 66.);
                    } else if (1..=3).contains(&self.page) {
                        let mut v = self.scope.saturating_sub(1);
                        segment(ui, p, &mut v, &SCOPES[1..], 66.);
                        self.scope = v + 1;
                    } else if self.page == 7 {
                        if let Some(at) = self.saved_at {
                            let elapsed = at.elapsed();
                            if elapsed < std::time::Duration::from_secs(3) {
                                let label = if self.notice.is_empty() {
                                    "已自动保存"
                                } else {
                                    &self.notice
                                };
                                pill_badge(
                                    ui,
                                    p.green.gamma_multiply(if p.dark { 0.18 } else { 0.12 }),
                                    p.green,
                                    &format!("✓  {label}"),
                                );
                                ui.ctx().request_repaint_after(
                                    std::time::Duration::from_secs(3).saturating_sub(elapsed),
                                );
                            } else {
                                self.saved_at = None;
                                if self.notice == "已自动保存" {
                                    self.notice.clear();
                                }
                            }
                        } else {
                            ui.label(
                                RichText::new("修改即自动保存")
                                    .font(font_regular(12.5))
                                    .color(p.muted),
                            );
                        }
                    }
                });
            },
        );

        ui.add_space(2.);
        row_divider(ui, p);
        ui.add_space(4.);

        // Keep Taskbar shell warning inside Settings -> 任务栏 when viewing that tab to avoid duplicate banners.
        let show_shell_global = !(self.page == 7 && self.selected_set == 2);
        for msg in [
            err.as_str(),
            self.error.as_str(),
            self.query_error.as_str(),
            if show_shell_global {
                self.shell_error.as_str()
            } else {
                ""
            },
        ] {
            if !msg.is_empty() {
                status_banner(ui, p, p.warn, msg);
                ui.add_space(2.);
            }
        }
        if !self.notice.is_empty() && self.page != 7 {
            status_banner(ui, p, p.green, &self.notice);
            ui.add_space(2.);
        }
        if !status.is_empty() && self.scope > 0 && self.page == 0 {
            status_banner(
                ui,
                p,
                p.warn,
                &format!("{status}  ·  点击上方连接状态进入设置"),
            );
            ui.add_space(2.);
        }
    }

    fn totals(&mut self, ui: &mut Ui, p: Palette) {
        let wide = ui.available_width() >= 780.;
        let day = Local::now().date_naive();
        let dates = starts(day);

        Frame::new()
            .fill(p.panel)
            .corner_radius(12)
            .stroke(Stroke::new(1., p.edge))
            .shadow(p.card_shadow())
            .inner_margin(Margin::symmetric(6, 6))
            .show(ui, |ui| {
                let (r, resp) = ui.allocate_exact_size(
                    vec2(ui.available_width(), if wide { 76. } else { 68. }),
                    Sense::hover(),
                );
                let width = r.width() / 4.;
                for (i, label) in PERIODS.iter().enumerate() {
                    let x0 = r.left() + width * i as f32;
                    let cell = Rect::from_min_size(pos2(x0, r.top()), vec2(width, r.height()));
                    if i > 0 {
                        ui.painter().vline(
                            x0,
                            r.shrink2(vec2(0., 13.)).y_range(),
                            Stroke::new(1., p.edge.gamma_multiply(0.85)),
                        );
                    }
                    let rsp = ui.interact(cell, resp.id.with(i), Sense::click());
                    let hovered = rsp.hovered() || rsp.has_focus();
                    if hovered {
                        ui.painter().rect_filled(cell.shrink(3.), 9, p.surface_alt);
                        right_font(
                            ui.painter(),
                            pos2(cell.right() - 14., cell.top() + 19.),
                            "›",
                            font_semibold(17.),
                            p.blue,
                        );
                    }
                    let pad_x = x0 + if wide { 16. } else { 11. };
                    left(
                        ui.painter(),
                        pos2(pad_x, r.top() + 19.),
                        label,
                        font_medium(13.),
                        if hovered { p.blue } else { p.sub },
                    );
                    let flow = self.cache.totals[i];
                    let value = flow.map(|f| bytes(f.total())).unwrap_or_else(|| "—".into());
                    metric(
                        ui,
                        pos2(pad_x, r.bottom() - 23.),
                        &value,
                        if wide { 25. } else { 20. },
                        p,
                    );
                    if rsp
                        .on_hover_cursor(CursorIcon::PointingHand)
                        .on_hover_ui(|ui| {
                            ui.spacing_mut().item_spacing.y = 4.;
                            if i != 3 {
                                ui.label(
                                    RichText::new(format!("{} 至 {day}", dates[i]))
                                        .font(font_semibold(12.5))
                                        .color(p.text),
                                );
                            }
                            ui.label(
                                RichText::new(sum_label(flow))
                                    .font(font_regular(12.5))
                                    .color(p.text),
                            );
                            if !self.cache.first.is_empty() {
                                ui.label(
                                    RichText::new(format!(
                                        "已存记录  {} 至 {}",
                                        self.cache.first, self.cache.last
                                    ))
                                    .font(font_regular(12.))
                                    .color(p.sub),
                                );
                            }
                            ui.label(
                                RichText::new("点击查看历史统计 ›")
                                    .font(font_medium(12.))
                                    .color(p.blue),
                            );
                        })
                        .clicked()
                    {
                        self.nav(5);
                        self.period = i;
                    }
                }
            });
    }

    pub(super) fn overview(&mut self, ui: &mut Ui, p: Palette) {
        self.totals(ui, p);
        ui.add_space(4.);
        let rates = self.worker.state.lock().unwrap().data.rates[self.scope];
        let side_by_side = ui.available_width() >= 720.;
        let row_height = if side_by_side {
            ((ui.available_height() - 335.) / 6.).clamp(38., 46.)
        } else {
            40.
        };
        let footer = if self.scope == 0 {
            86.
        } else {
            4. * row_height + 84.
        };
        let h = (ui.available_height() - footer - 84.).clamp(152., 520.);

        card(p)
            .inner_margin(Margin::symmetric(18, 14))
            .show(ui, |ui| {
                let (title, _) =
                    ui.allocate_exact_size(vec2(ui.available_width(), 36.), Sense::hover());
                let wide = title.width() >= 660.;
                let mut cursor_x = title.left();
                for (i, (label, c)) in [("下载", p.blue), ("上传", p.green)]
                    .into_iter()
                    .enumerate()
                {
                    let icon_center = pos2(cursor_x + 15., title.center().y);
                    ui.painter().rect_filled(
                        Rect::from_center_size(icon_center, Vec2::splat(30.)),
                        9,
                        c.gamma_multiply(if p.dark { 0.17 } else { 0.11 }),
                    );
                    let st = Stroke::new(1.9, c);
                    if i == 0 {
                        ui.painter().line_segment(
                            [icon_center + vec2(0., -6.), icon_center + vec2(0., 5.5)],
                            st,
                        );
                        ui.painter().add(Shape::line(
                            vec![
                                icon_center + vec2(-4.2, 1.5),
                                icon_center + vec2(0., 6.),
                                icon_center + vec2(4.2, 1.5),
                            ],
                            st,
                        ));
                    } else {
                        ui.painter().line_segment(
                            [icon_center + vec2(0., 6.), icon_center + vec2(0., -5.5)],
                            st,
                        );
                        ui.painter().add(Shape::line(
                            vec![
                                icon_center + vec2(-4.2, -1.5),
                                icon_center + vec2(0., -6.),
                                icon_center + vec2(4.2, -1.5),
                            ],
                            st,
                        ));
                    }

                    let label_rect = left(
                        ui.painter(),
                        pos2(cursor_x + 39., title.center().y),
                        label,
                        font_medium(14.),
                        p.sub,
                    );
                    let value = rates
                        .map(|f| speed(if i == 0 { f.down } else { f.up }))
                        .unwrap_or_else(|| "—".into());
                    let val_rect = metric(
                        ui,
                        pos2(label_rect.right() + 10., title.center().y),
                        &value,
                        if wide { 24. } else { 20. },
                        p,
                    );
                    // Stable minimum anchor prevents Upload label jitter as Download digits change.
                    cursor_x = (val_rect.right() + if wide { 28. } else { 20. })
                        .max(title.left() + if wide { 264. } else { 212. });
                }

                let rect = Rect::from_min_size(
                    pos2(title.right() - 114., title.center().y - CONTROL_H * 0.5),
                    vec2(114., CONTROL_H),
                );
                ui.scope_builder(UiBuilder::new().max_rect(rect), |ui| {
                    ComboBox::from_id_salt("time")
                        .width(114.)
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
            let adapter = self.worker.state.lock().unwrap().adapter.clone();
            let mut open_settings = false;
            card(p)
                .inner_margin(Margin::symmetric(18, 14))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            ui.spacing_mut().item_spacing.y = 4.;
                            ui.horizontal(|ui| {
                                ui.label(
                                    RichText::new("当前统计网卡")
                                        .font(font_medium(13.))
                                        .color(p.sub),
                                );
                                pill_badge(
                                    ui,
                                    p.selected,
                                    p.blue,
                                    if adapter.is_empty() {
                                        "未连接"
                                    } else {
                                        &adapter
                                    },
                                );
                            });
                            ui.label(
                                RichText::new(
                                    "网卡模式统计所选物理或虚拟接口的全部流量。切换至「代理」或「直连」可查看应用与网站排行。",
                                )
                                .font(font_regular(12.5))
                                .color(p.sub),
                            );
                        });
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if secondary_button(ui, p, "切换网卡 ›").clicked() {
                                open_settings = true;
                            }
                        });
                    });
                });
            if open_settings {
                self.nav(7);
                self.selected_set = 0;
            }
        } else if side_by_side {
            ui.spacing_mut().item_spacing.x = 14.;
            ui.columns(2, |cols| {
                self.top(&mut cols[0], p, 2, row_height);
                self.top(&mut cols[1], p, 3, row_height);
            });
        } else {
            self.top(ui, p, 2, row_height);
            ui.add_space(4.);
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
        card(p)
            .inner_margin(Margin::symmetric(18, 13))
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 0.;
                let (head, resp) =
                    ui.allocate_exact_size(vec2(ui.available_width(), 30.), Sense::click());
                left(
                    ui.painter(),
                    head.left_center(),
                    if page == 2 {
                        "应用排行"
                    } else {
                        "网站排行"
                    },
                    font_semibold(16.),
                    p.text,
                );
                let link_c = if resp.hovered() { p.blue } else { p.sub };
                right_font(
                    ui.painter(),
                    head.right_center() - vec2(15., 0.),
                    "今日",
                    font_medium(13.),
                    link_c,
                );
                let c = head.right_center() - vec2(5., 0.);
                ui.painter().add(Shape::line(
                    vec![c + vec2(-2., -4.5), c + vec2(2.5, 0.), c + vec2(-2., 4.5)],
                    Stroke::new(1.5, link_c),
                ));
                if resp.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                    selected = Some(String::new());
                }
                ui.add_space(6.);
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
                        font_regular(13.5),
                        p.muted,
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
                            r.left() + 36. ..=r.right(),
                            r.top(),
                            Stroke::new(1., p.edge_subtle),
                        );
                    }
                    if rsp.hovered() || rsp.has_focus() {
                        ui.painter()
                            .rect_filled(r.expand2(vec2(7., -2.)), 8, p.surface_alt);
                    }
                    badge(ui, r.left_center() + vec2(13., 0.), name, page == 3);
                    let bar_x =
                        (r.left() + r.width() * 0.44).clamp(r.left() + 144., r.left() + 206.);
                    let text_rect = Rect::from_min_max(
                        r.left_top() + vec2(36., 0.),
                        pos2(bar_x - 10., r.bottom()),
                    );
                    let display_name = if page == 2 {
                        display_app_name(name)
                    } else {
                        name.as_str()
                    };
                    ellipsis(
                        ui.painter(),
                        text_rect,
                        display_name,
                        font_medium(14.),
                        p.text,
                    );
                    let ratio = flow.total() as f32 / rows[0].1.total().max(1) as f32;
                    let bar_right = (r.right() - 86.).max(bar_x + 18.);
                    let bar = Rect::from_min_max(
                        pos2(bar_x, r.center().y - 3.),
                        pos2(bar_right, r.center().y + 3.),
                    );
                    progress(ui.painter(), bar, ratio, p);
                    right_font(
                        ui.painter(),
                        r.right_center(),
                        bytes(flow.total()),
                        font_medium(13.5),
                        p.text,
                    );
                    if rsp
                        .on_hover_cursor(CursorIcon::PointingHand)
                        .on_hover_ui(|ui| {
                            ui.spacing_mut().item_spacing.y = 3.;
                            ui.label(RichText::new(name).font(font_semibold(13.)).color(p.text));
                            ui.label(
                                RichText::new(sum_label(Some(*flow)))
                                    .font(font_regular(12.5))
                                    .color(p.sub),
                            );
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
