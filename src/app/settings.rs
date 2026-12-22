use super::*;
use std::time::{Duration, Instant};

const SETTING_TABS: [&str; 7] = [
    "常规",
    "Clash 连接",
    "任务栏",
    "悬浮窗",
    "流量提醒",
    "数据管理",
    "关于",
];

const RETENTION_PRESETS: [i32; 8] = [-1, 0, 1, 7, 30, 90, 180, 365];

const FONT_PRESETS: [&str; 5] = [
    "Segoe UI",
    "Microsoft YaHei UI",
    "Cascadia Mono",
    "Consolas",
    "Arial",
];

impl App {
    pub(super) fn commit(&mut self, c: Config, secret: Option<&str>) -> anyhow::Result<()> {
        if !c.endpoint.trim().is_empty() {
            crate::clash::address(&c.endpoint)?;
        }
        let mut guard = self.worker.settings.lock().unwrap();
        guard.2.flush(&mut self.db)?;
        let startup = c.autostart != self.cfg.autostart;
        if startup {
            crate::platform::autostart(c.autostart)?
        }
        if let Err(e) = self.db.save(&c, secret, Local::now().date_naive()) {
            if startup {
                let _ = crate::platform::autostart(self.cfg.autostart);
            }
            return Err(e);
        }
        guard.0 = c.clone();
        guard.1 += 1;
        self.cfg = c;
        self.dirty = true;
        Ok(())
    }

    pub(super) fn apply_config(
        &mut self,
        ctx: Option<&Context>,
        next: Config,
        secret: Option<&str>,
        message: &str,
    ) -> bool {
        if let Err(e) = self.commit(next, secret) {
            self.error = e.to_string();
            self.edit = self.cfg.clone();
            self.custom_days = self.cfg.days;
            return false;
        }
        if let Some(ctx) = ctx {
            theme(ctx, self.cfg.theme);
        }
        self.edit = self.cfg.clone();
        self.custom_days = self.cfg.days;
        self.pending_save_at = None;
        self.error.clear();
        self.notice = message.into();
        self.saved_at = Some(Instant::now());
        true
    }

    pub(super) fn flush_debounced_save(&mut self, ctx: Option<&Context>) {
        if self.pending_save_at.is_some() {
            self.pending_save_at = None;
            if self.edit != self.cfg {
                let next = self.edit.clone();
                self.apply_config(ctx, next, None, "已自动保存");
            }
        }
    }

    pub(super) fn commit_endpoint_draft(&mut self, ctx: Option<&Context>) {
        let trimmed = self.endpoint_draft.trim().to_owned();
        if trimmed == self.cfg.endpoint {
            return;
        }
        if !trimmed.is_empty()
            && let Err(e) = crate::clash::address(&trimmed)
        {
            self.error = e.to_string();
            return;
        }
        let mut next = self.edit.clone();
        next.endpoint = trimmed.clone();
        if self.apply_config(ctx, next, Some(""), "连接地址已自动保存") {
            self.endpoint_draft = trimmed;
            self.secret_draft.clear();
        }
    }

    pub(super) fn commit_secret_draft(&mut self, ctx: Option<&Context>) {
        if self.secret_draft.is_empty() || self.cfg.endpoint.is_empty() {
            return;
        }
        let secret = self.secret_draft.clone();
        let next = self.edit.clone();
        if self.apply_config(ctx, next, Some(&secret), "凭据已自动保存") {
            self.secret_draft.clear();
        }
    }

    pub(super) fn apply_retention_change(&mut self, ctx: &Context, next_days: [i32; 6]) {
        if next_days == self.cfg.days {
            return;
        }
        let mut candidate = self.edit.clone();
        candidate.days = next_days;
        if store::affected(Local::now().date_naive(), &self.cfg, &candidate).is_empty() {
            self.apply_config(Some(ctx), candidate, None, "已自动保存");
        } else {
            self.pending_days = Some(next_days);
            self.confirm = Some(6);
        }
    }

    fn schedule_debounced_save(&mut self, ctx: &Context) {
        self.pending_save_at = Some(Instant::now() + Duration::from_millis(320));
        ctx.request_repaint_after(Duration::from_millis(340));
    }

    pub(super) fn settings(&mut self, ui: &mut Ui, p: Palette) {
        if let Some(due) = self.pending_save_at {
            if Instant::now() >= due {
                self.flush_debounced_save(Some(ui.ctx()));
            } else {
                ui.ctx()
                    .request_repaint_after(due.saturating_duration_since(Instant::now()));
            }
        }

        let prev_tab = self.selected_set;
        if pill_tabs(ui, p, &mut self.selected_set, &SETTING_TABS) && prev_tab != self.selected_set
        {
            if prev_tab == 1 {
                self.commit_endpoint_draft(Some(ui.ctx()));
                self.commit_secret_draft(Some(ui.ctx()));
            }
            self.flush_debounced_save(Some(ui.ctx()));
        }

        ui.add_space(6.);
        ScrollArea::vertical()
            .auto_shrink([false, false])
            .id_salt(("settings", self.selected_set))
            .show(ui, |ui| {
                self.settings_content(ui, p);
                ui.add_space(6.);
            });

        if let Some(i) = self.confirm {
            self.confirm_cleanup(ui, p, i);
        }
    }

    fn settings_content(&mut self, ui: &mut Ui, p: Palette) {
        match self.selected_set {
            0 => self.tab_general(ui, p),
            1 => self.tab_connection(ui, p),
            2 => self.tab_widget(ui, p, false),
            3 => self.tab_widget(ui, p, true),
            4 => self.tab_alerts(ui, p),
            5 => self.tab_data(ui, p),
            _ => self.tab_about(ui, p),
        }
    }

    fn tab_general(&mut self, ui: &mut Ui, p: Palette) {
        let (adapter_active, adapter_names) = {
            let s = self.worker.state.lock().unwrap();
            (s.adapter.clone(), s.names.clone())
        };
        let mut save_now = false;

        setting_group(ui, p, "外观与网络接口", |ui| {
            setting_row(
                ui,
                p,
                "界面主题",
                "切换浅色、深色或跟随系统外观",
                false,
                |ui| {
                    if segment_card(
                        ui,
                        p,
                        &mut self.edit.theme,
                        &["跟随系统", "浅色", "深色"],
                        80.,
                    ) {
                        save_now = true;
                    }
                },
            );

            let desc = if adapter_active.is_empty() {
                "当前未检测到活跃网卡".to_owned()
            } else {
                format!("当前活跃：{adapter_active}")
            };
            setting_row(ui, p, "统计网卡", &desc, true, |ui| {
                let prev = self.edit.adapter.clone();
                let label = if self.edit.adapter.is_empty() {
                    "自动选择（优先默认路由）"
                } else {
                    &self.edit.adapter
                };
                ComboBox::from_id_salt("nic")
                    .selected_text(label)
                    .width(230.)
                    .truncate()
                    .show_ui(ui, |ui| {
                        ui.selectable_value(
                            &mut self.edit.adapter,
                            String::new(),
                            "自动选择（优先默认路由）",
                        );
                        for n in &adapter_names {
                            ui.selectable_value(&mut self.edit.adapter, n.clone(), n);
                        }
                    });
                if self.edit.adapter != prev {
                    save_now = true;
                }
            });
        });

        if cfg!(windows) {
            setting_group(ui, p, "启动与后台运行", |ui| {
                setting_row(
                    ui,
                    p,
                    "显示系统托盘图标",
                    "在任务栏通知区域常驻图标，单击快速唤回主窗口",
                    false,
                    |ui| {
                        if toggle_switch(ui, p, &mut self.edit.tray).changed() {
                            save_now = true;
                        }
                    },
                );
                setting_row(
                    ui,
                    p,
                    "关闭主窗口后继续后台监测",
                    "关闭窗口时隐藏到后台并释放界面渲染资源",
                    true,
                    |ui| {
                        if toggle_switch(ui, p, &mut self.edit.background).changed() {
                            save_now = true;
                        }
                    },
                );
                setting_row(
                    ui,
                    p,
                    "开机自动启动",
                    "登录当前 Windows 账户时自动静默启动，移动程序后自动更新路径",
                    true,
                    |ui| {
                        if toggle_switch(ui, p, &mut self.edit.autostart).changed() {
                            save_now = true;
                        }
                    },
                );
                setting_row(
                    ui,
                    p,
                    "启动时隐藏主窗口",
                    "静默启动到后台，再次打开程序或点击托盘即可唤回",
                    true,
                    |ui| {
                        if toggle_switch(ui, p, &mut self.edit.hidden).changed() {
                            save_now = true;
                        }
                    },
                );
            });
        } else {
            setting_group(ui, p, "启动设置", |ui| {
                setting_row(
                    ui,
                    p,
                    "开机自动启动",
                    "写入 XDG 自启项（~/.config/autostart/clashflux.desktop）",
                    false,
                    |ui| {
                        if toggle_switch(ui, p, &mut self.edit.autostart).changed() {
                            save_now = true;
                        }
                    },
                );
            });
        }

        let mut request_quit = false;
        setting_group(ui, p, "监测控制", |ui| {
            setting_row(
                ui,
                p,
                "退出后台监测",
                "提交未落盘的流量增量并完全退出程序与桌面组件",
                false,
                |ui| {
                    if danger_button(ui, p, "退出监测", false).clicked() {
                        request_quit = true;
                    }
                },
            );
        });

        if save_now {
            let next = self.edit.clone();
            self.apply_config(Some(ui.ctx()), next, None, "已自动保存");
        }
        if request_quit {
            self.quit = true;
            ui.ctx().send_viewport_cmd(ViewportCommand::Close);
        }
    }

    fn tab_connection(&mut self, ui: &mut Ui, p: Palette) {
        let (status, tick, transport) = {
            let s = self.worker.state.lock().unwrap();
            (s.status.clone(), s.tick, s.transport.clone())
        };
        let ok = status.is_empty() && tick > 0;
        let accent = if ok { p.green } else { p.warn };

        Frame::new()
            .fill(p.panel)
            .corner_radius(12)
            .stroke(Stroke::new(1., accent.gamma_multiply(0.35)))
            .shadow(p.card_shadow())
            .inner_margin(Margin::symmetric(18, 14))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    let (icon_r, _) = ui.allocate_exact_size(vec2(38., 38.), Sense::hover());
                    ui.painter().rect_filled(
                        icon_r,
                        10,
                        accent.gamma_multiply(if p.dark { 0.18 } else { 0.11 }),
                    );
                    ui.painter()
                        .circle_filled(icon_r.center(), 6., accent.gamma_multiply(0.3));
                    ui.painter().circle_filled(icon_r.center(), 4., accent);
                    ui.add_space(4.);
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 3.;
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new(if ok {
                                    "已连接到 Clash 内核"
                                } else if tick == 0 {
                                    "正在尝试连接内核..."
                                } else {
                                    "内核未连接，正在自动重试"
                                })
                                .font(font_semibold(15.))
                                .color(p.text),
                            );
                            if !transport.is_empty() {
                                pill_badge(
                                    ui,
                                    accent.gamma_multiply(if p.dark { 0.18 } else { 0.12 }),
                                    accent,
                                    &transport,
                                );
                            }
                        });
                        let subtitle = if ok {
                            if self.cfg.endpoint.is_empty() {
                                "当前为自动识别模式（优先 Clash Verge 命名管道）".to_owned()
                            } else {
                                format!("手动控制接口：{}", self.cfg.endpoint)
                            }
                        } else if !status.is_empty() {
                            status
                        } else {
                            "等待首次连接响应".to_owned()
                        };
                        ui.label(
                            RichText::new(subtitle)
                                .font(font_regular(12.5))
                                .color(if ok { p.sub } else { p.warn }),
                        );
                    });
                });
            });
        ui.add_space(8.);

        let mut commit_endpoint = false;
        let mut commit_secret = false;
        let mut clear_secret = false;

        setting_group(ui, p, "本机控制接口", |ui| {
            Frame::new()
                .inner_margin(Margin::symmetric(0, 13))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.spacing_mut().item_spacing.y = 6.;
                    ui.label(
                        RichText::new("控制接口地址")
                            .font(font_medium(14.))
                            .color(p.text),
                    );
                    ui.horizontal(|ui| {
                        let input_w = (ui.available_width() - 120.).clamp(240., 380.);
                        let resp = ui.add_sized(
                            vec2(input_w, CONTROL_H),
                            TextEdit::singleline(&mut self.endpoint_draft)
                                .font(font_mono(13.))
                                .margin(Margin::symmetric(10, 6))
                                .hint_text("留空自动识别 Clash Verge / Mihomo，例如 127.0.0.1:9090"),
                        );
                        if resp.lost_focus()
                            || (resp.has_focus() && ui.input(|i| i.key_pressed(Key::Enter)))
                        {
                            commit_endpoint = true;
                        }
                        if !self.endpoint_draft.trim().is_empty()
                            && secondary_button(ui, p, "恢复自动识别").clicked()
                        {
                            self.endpoint_draft.clear();
                            commit_endpoint = true;
                        }
                    });
                    let draft = self.endpoint_draft.trim();
                    if !draft.is_empty()
                        && let Err(e) = crate::clash::address(draft)
                    {
                        ui.label(
                            RichText::new(e.to_string())
                                .font(font_regular(12.5))
                                .color(p.warn),
                        );
                    } else {
                        ui.label(
                            RichText::new(
                                "仅允许本机回环 HTTP 地址（回车或移开焦点后自动保存）。请勿填写代理端口或订阅链接。",
                            )
                            .font(font_regular(12.5))
                            .color(p.sub),
                        );
                    }
                });

            row_divider(ui, p);

            let has_endpoint = !self.cfg.endpoint.is_empty();
            Frame::new()
                .inner_margin(Margin::symmetric(0, 13))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.spacing_mut().item_spacing.y = 6.;
                    ui.add_enabled_ui(has_endpoint, |ui| {
                        ui.label(
                            RichText::new("控制接口 Secret")
                                .font(font_medium(14.))
                                .color(if has_endpoint { p.text } else { p.muted }),
                        );
                        ui.horizontal(|ui| {
                            let w = (ui.available_width() - 210.).clamp(200., 340.);
                            let resp = ui.add_sized(
                                vec2(w, CONTROL_H),
                                TextEdit::singleline(&mut self.secret_draft)
                                    .font(font_mono(13.))
                                    .margin(Margin::symmetric(10, 6))
                                    .password(!self.show_secret)
                                    .hint_text(if has_endpoint {
                                        "输入新 Secret（回车或移开焦点自动保存）"
                                    } else {
                                        "自动识别模式无需手动输入 Secret"
                                    }),
                            );
                            if resp.lost_focus()
                                || (resp.has_focus() && ui.input(|i| i.key_pressed(Key::Enter)))
                            {
                                commit_secret = true;
                            }
                            if secondary_button(
                                ui,
                                p,
                                if self.show_secret { "隐藏" } else { "显示" },
                            )
                            .clicked()
                            {
                                self.show_secret = !self.show_secret;
                            }
                            if danger_button(ui, p, "清除凭据", false).clicked() {
                                clear_secret = true;
                            }
                        });
                    });
                    ui.label(
                        RichText::new(
                            "凭据仅通过当前 Windows 用户的 DPAPI 加密保存于本地数据库；更改控制地址后需重新填写。",
                        )
                        .font(font_regular(12.5))
                        .color(p.sub),
                    );
                });
        });

        status_banner(
            ui,
            p,
            p.blue,
            "隐私说明：ClashFlux 仅只读调用本地控制接口与 Clash Verge 本地订阅缓存，不会主动联系机场服务器或修改代理配置。",
        );

        if commit_endpoint {
            self.commit_endpoint_draft(Some(ui.ctx()));
        }
        if commit_secret {
            self.commit_secret_draft(Some(ui.ctx()));
        }
        if clear_secret {
            let next = self.edit.clone();
            if self.apply_config(Some(ui.ctx()), next, Some(""), "已清除保存的凭据") {
                self.secret_draft.clear();
            }
        }
    }

    fn tab_widget(&mut self, ui: &mut Ui, p: Palette, floating: bool) {
        if !cfg!(windows) {
            setting_group(ui, p, "", |ui| {
                empty_state(
                    ui,
                    p,
                    "此组件仅在 Windows 版提供",
                    "Linux 版本暂不支持任务栏嵌入与置顶悬浮窗",
                );
            });
            return;
        }

        let mut save_now = false;
        let mut save_debounced = false;
        let mut switch_to_float = false;

        let (title, desc, group_title) = if floating {
            (
                "显示置顶悬浮窗",
                "按住可自由拖动并自动记住位置，双击打开主窗口，右键弹出快捷菜单",
                "桌面悬浮窗",
            )
        } else {
            (
                "在 Windows 任务栏显示网速",
                "逐像素透明贴靠于托盘左侧，自动避让全屏应用与任务栏自动隐藏",
                "任务栏显示",
            )
        };

        let shell_problem = if !floating {
            self.shell_error.clone()
        } else {
            String::new()
        };

        setting_group(ui, p, group_title, |ui| {
            let enabled = if floating {
                &mut self.edit.floating
            } else {
                &mut self.edit.taskbar
            };
            setting_row(ui, p, title, desc, false, |ui| {
                if toggle_switch(ui, p, enabled).changed() {
                    save_now = true;
                }
                if !floating && *enabled && shell_problem.is_empty() {
                    ui.add_space(6.);
                    pill_badge(
                        ui,
                        p.green.gamma_multiply(if p.dark { 0.18 } else { 0.11 }),
                        p.green,
                        "已贴靠任务栏",
                    );
                }
            });

            if floating && self.edit.floating {
                setting_row(
                    ui,
                    p,
                    "锁定悬浮窗位置",
                    "防止桌面操作时误拖动，双击仍可打开主窗口",
                    true,
                    |ui| {
                        if toggle_switch(ui, p, &mut self.edit.float_locked).changed() {
                            save_now = true;
                        }
                        if self.edit.float_pos.is_some()
                            && secondary_button(ui, p, "重置位置").clicked()
                        {
                            self.edit.float_pos = None;
                            save_now = true;
                        }
                    },
                );
            }

            if !floating && self.edit.taskbar && !shell_problem.is_empty() {
                row_divider(ui, p);
                Frame::new()
                    .inner_margin(Margin::symmetric(0, 10))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        Frame::new()
                            .fill(p.warn.gamma_multiply(if p.dark { 0.15 } else { 0.09 }))
                            .stroke(Stroke::new(1., p.warn.gamma_multiply(0.32)))
                            .corner_radius(9)
                            .inner_margin(Margin::symmetric(12, 8))
                            .show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                ui.horizontal(|ui| {
                                    ui.label(
                                        RichText::new(&shell_problem)
                                            .font(font_regular(13.))
                                            .color(p.text),
                                    );
                                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                        if !self.edit.floating
                                            && secondary_button(ui, p, "改用悬浮窗").clicked()
                                        {
                                            switch_to_float = true;
                                        }
                                    });
                                });
                            });
                    });
            }

            row_divider(ui, p);
            Frame::new()
                .inner_margin(Margin::symmetric(0, 10))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    let w = if floating {
                        &self.edit.float
                    } else {
                        &self.edit.bar
                    };
                    widget_preview(ui, p, w, floating);
                });
        });

        let w = if floating {
            &mut self.edit.float
        } else {
            &mut self.edit.bar
        };

        setting_group(ui, p, "显示项目（至少保留一项）", |ui| {
            Frame::new()
                .inner_margin(Margin::symmetric(0, 10))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = vec2(8., 8.);
                        for (i, label) in [
                            "代理下载",
                            "代理上传",
                            "全局下载",
                            "全局上传",
                            "今日代理",
                            "本月代理",
                            "套餐剩余",
                        ]
                        .iter()
                        .enumerate()
                        {
                            if chip_toggle(ui, p, &mut w.items[i], label).changed() {
                                if !w.items.iter().any(|v| *v) {
                                    w.items[i] = true;
                                } else {
                                    save_now = true;
                                }
                            }
                        }
                    });
                });
        });

        setting_group(ui, p, "外观与配色", |ui| {
            setting_row(
                ui,
                p,
                "速度显示单位",
                "自动按流量大小在 B/s、KB/s、MB/s 之间切换",
                false,
                |ui| {
                    if segment_card(ui, p, &mut w.unit, &["自动", "KB/s", "MB/s"], 68.) {
                        save_now = true;
                    }
                },
            );

            setting_row(
                ui,
                p,
                "字体与字号",
                "选择常用 Windows 字体并微调显示字号",
                true,
                |ui| {
                    // Compact [-] [14 px] [+] stepper
                    if ui
                        .add_enabled(
                            w.size < 22,
                            Button::new(RichText::new("+").font(font_semibold(14.)))
                                .fill(p.panel)
                                .stroke(Stroke::new(1., p.edge))
                                .corner_radius(7)
                                .min_size(vec2(28., CONTROL_H)),
                        )
                        .on_hover_cursor(CursorIcon::PointingHand)
                        .clicked()
                    {
                        w.size = (w.size + 1).min(22);
                        save_now = true;
                    }
                    let size_resp = ui.add_sized(
                        vec2(58., CONTROL_H),
                        DragValue::new(&mut w.size)
                            .range(10..=22)
                            .speed(0.15)
                            .suffix(" px"),
                    );
                    if size_resp.drag_stopped() || size_resp.lost_focus() {
                        save_now = true;
                    } else if size_resp.changed() {
                        save_debounced = true;
                    }
                    if ui
                        .add_enabled(
                            w.size > 10,
                            Button::new(RichText::new("−").font(font_semibold(14.)))
                                .fill(p.panel)
                                .stroke(Stroke::new(1., p.edge))
                                .corner_radius(7)
                                .min_size(vec2(28., CONTROL_H)),
                        )
                        .on_hover_cursor(CursorIcon::PointingHand)
                        .clicked()
                    {
                        w.size = w.size.saturating_sub(1).max(10);
                        save_now = true;
                    }

                    ui.add_space(8.);
                    let prev_font = w.font.clone();
                    ComboBox::from_id_salt(("widget_font", floating))
                        .selected_text(&w.font)
                        .width(164.)
                        .show_ui(ui, |ui| {
                            for preset in FONT_PRESETS {
                                ui.selectable_value(&mut w.font, preset.to_owned(), preset);
                            }
                        });
                    if w.font != prev_font {
                        save_now = true;
                    }
                },
            );

            setting_row(
                ui,
                p,
                "下载与上传强调色",
                "用于方向箭头与悬浮窗迷你趋势曲线",
                true,
                |ui| {
                    let default_colors = crate::model::Widget::default().colors;
                    if w.colors != default_colors && secondary_button(ui, p, "恢复默认").clicked()
                    {
                        w.colors = default_colors;
                        save_now = true;
                    }
                    if color_swatch(ui, &mut w.colors[1]).changed() {
                        save_debounced = true;
                    }
                    ui.label(RichText::new("上传").font(font_regular(13.)).color(p.sub));
                    ui.add_space(12.);
                    if color_swatch(ui, &mut w.colors[0]).changed() {
                        save_debounced = true;
                    }
                    ui.label(RichText::new("下载").font(font_regular(13.)).color(p.sub));
                },
            );
        });

        if switch_to_float {
            self.edit.floating = true;
            let next = self.edit.clone();
            self.apply_config(Some(ui.ctx()), next, None, "已开启桌面悬浮窗");
            self.selected_set = 3;
        } else if save_now {
            let next = self.edit.clone();
            self.apply_config(Some(ui.ctx()), next, None, "已自动保存");
        } else if save_debounced {
            self.schedule_debounced_save(ui.ctx());
        }
    }

    fn tab_alerts(&mut self, ui: &mut Ui, p: Palette) {
        if self.cfg.days[0] == 0 || self.cfg.days[1] == 0 {
            status_banner(
                ui,
                p,
                p.warn,
                "当前已停止保存每日流量或应用汇总，对应的累计用量提醒将不会触发。",
            );
            ui.add_space(6.);
        }

        let mut save_now = false;
        let mut save_debounced = false;

        let usage_items = [
            (
                0,
                "每日代理流量",
                "单日代理总流量达到阈值时发送通知",
                " GB",
                100000.,
            ),
            (
                1,
                "每月代理流量",
                "自然月代理总流量达到阈值时发送通知",
                " GB",
                100000.,
            ),
            (
                2,
                "单应用每日流量",
                "任意单个应用单日代理流量达到阈值时发送通知",
                " GB",
                100000.,
            ),
        ];
        setting_group(ui, p, "代理流量阈值提醒", |ui| {
            for (idx, (i, title, desc, suffix, max)) in usage_items.into_iter().enumerate() {
                setting_row(ui, p, title, desc, idx > 0, |ui| {
                    if toggle_switch(ui, p, &mut self.edit.alerts[i]).changed() {
                        save_now = true;
                    }
                    ui.add_space(10.);
                    ui.add_enabled_ui(self.edit.alerts[i], |ui| {
                        let resp = ui.add_sized(
                            vec2(82., CONTROL_H),
                            DragValue::new(&mut self.edit.limits[i])
                                .range(0.01..=max)
                                .speed(0.1)
                                .max_decimals(1)
                                .suffix(suffix),
                        );
                        if resp.drag_stopped() || resp.lost_focus() {
                            save_now = true;
                        } else if resp.changed() {
                            save_debounced = true;
                        }
                        ui.label(RichText::new("达到").font(font_regular(12.5)).color(p.sub));
                    });
                });
            }
        });

        let sub_items = [
            (
                3,
                "套餐剩余比例",
                "当前订阅剩余流量低于或等于该比例时发送通知",
                " %",
                100.,
            ),
            (
                4,
                "订阅到期预警",
                "距离订阅到期不足或等于设定天数时发送通知",
                " 天",
                365.,
            ),
        ];
        setting_group(ui, p, "订阅余量与到期提醒", |ui| {
            for (idx, (i, title, desc, suffix, max)) in sub_items.into_iter().enumerate() {
                setting_row(ui, p, title, desc, idx > 0, |ui| {
                    if toggle_switch(ui, p, &mut self.edit.alerts[i]).changed() {
                        save_now = true;
                    }
                    ui.add_space(10.);
                    ui.add_enabled_ui(self.edit.alerts[i], |ui| {
                        let resp = ui.add_sized(
                            vec2(82., CONTROL_H),
                            DragValue::new(&mut self.edit.limits[i])
                                .range(if i == 4 { 1.0..=max } else { 0.01..=max })
                                .speed(if i == 4 { 0.2 } else { 0.1 })
                                .max_decimals(if i == 4 { 0 } else { 1 })
                                .suffix(suffix),
                        );
                        if resp.drag_stopped() || resp.lost_focus() {
                            save_now = true;
                        } else if resp.changed() {
                            save_debounced = true;
                        }
                        ui.label(
                            RichText::new("低于或等于")
                                .font(font_regular(12.5))
                                .color(p.sub),
                        );
                    });
                });
            }
        });

        ui.label(
            RichText::new(
                "通过 Windows 系统通知发出提醒，同一周期持续超限不会重复弹出。订阅提醒依赖 Clash Verge 本地缓存。",
            )
            .font(font_regular(12.5))
            .color(p.muted),
        );

        if save_now {
            let next = self.edit.clone();
            self.apply_config(Some(ui.ctx()), next, None, "已自动保存");
        } else if save_debounced {
            self.schedule_debounced_save(ui.ctx());
        }
    }

    fn tab_data(&mut self, ui: &mut Ui, p: Palette) {
        let size: u64 = [
            self.path.clone(),
            self.path.with_extension("sqlite-wal"),
            self.path.with_extension("sqlite-shm"),
        ]
        .iter()
        .filter_map(|f| f.metadata().ok())
        .map(|m| m.len())
        .sum();
        let total_rows: u64 = self.counts.iter().sum();
        let mut next_retention: Option<[i32; 6]> = None;
        let mut request_compact = false;

        card(p)
            .inner_margin(Margin::symmetric(18, 15))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 4.;
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new("本地 SQLite 数据库")
                                    .font(font_medium(13.))
                                    .color(p.sub),
                            );
                            pill_badge(
                                ui,
                                p.surface_alt,
                                p.sub,
                                &format!("共 {total_rows} 条记录"),
                            );
                        });
                        metric_inline(ui, &bytes(size), 24., p);
                        ui.add(
                            Label::new(
                                RichText::new(self.path.display().to_string())
                                    .font(font_mono(12.))
                                    .color(p.muted),
                            )
                            .truncate(),
                        )
                        .on_hover_text(self.path.display().to_string());
                    });
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let is_default = self.cfg.days == Config::default().days;
                        if ui
                            .add_enabled(
                                !is_default,
                                Button::new(
                                    RichText::new("恢复推荐期限")
                                        .font(font_medium(13.))
                                        .color(if is_default { p.muted } else { p.text }),
                                )
                                .fill(if is_default { p.surface_alt } else { p.panel })
                                .stroke(Stroke::new(
                                    1.,
                                    if is_default { p.edge_subtle } else { p.edge },
                                ))
                                .corner_radius(8)
                                .min_size(vec2(0., CONTROL_H)),
                            )
                            .clicked()
                        {
                            next_retention = Some(Config::default().days);
                        }
                        if secondary_button(ui, p, "整理数据库")
                            .on_hover_text(
                                "合并 WAL 日志并执行 VACUUM 回收已删除记录占用的磁盘空间",
                            )
                            .clicked()
                        {
                            request_compact = true;
                        }
                    });
                });
            });
        ui.add_space(8.);

        let descs = [
            "用于今日、本周、本月与历史累计",
            "用于应用排行与关联网站查询",
            "用于网站排行与反向查询应用",
            "用于各代理节点的用量排行",
            "用于流量概览近期网速曲线",
            "记录单条连接明细（默认关闭）",
        ];

        setting_group(ui, p, "分类保留期限与清理", |ui| {
            for (i, name) in DIMENSIONS.iter().enumerate() {
                let count = self.counts[i];
                let current_v = self.cfg.days[i];
                let is_custom = self.custom_retention[i]
                    || (current_v > 0 && !RETENTION_PRESETS.contains(&current_v));
                ui.push_id(i, |ui| {
                    setting_row(ui, p, name, descs[i], i > 0, |ui| {
                        // Disable clear button when record count is 0 to reduce visual red noise.
                        ui.add_enabled_ui(count > 0, |ui| {
                            if danger_button(ui, p, "清理", false).clicked() {
                                self.confirm = Some(i);
                            }
                        });
                        ui.add_space(6.);

                        // Keep ComboBox column strictly aligned across all 6 rows; custom input sits to its left.
                        let mut selected = current_v;
                        let label = |n: i32| match n {
                            -1 => "永久保留".into(),
                            0 => "不保存".into(),
                            n => format!("{n} 天"),
                        };
                        let combo_text = if is_custom {
                            "自定义".into()
                        } else {
                            label(selected)
                        };
                        ComboBox::from_id_salt("keep")
                            .selected_text(combo_text)
                            .width(106.)
                            .show_ui(ui, |ui| {
                                for n in RETENTION_PRESETS {
                                    if ui.selectable_value(&mut selected, n, label(n)).clicked() {
                                        self.custom_retention[i] = false;
                                    }
                                }
                                if ui.button("自定义天数...").clicked() {
                                    self.custom_retention[i] = true;
                                    self.custom_days[i] = current_v.max(14);
                                    if !RETENTION_PRESETS.contains(&self.custom_days[i]) {
                                        selected = self.custom_days[i];
                                    }
                                    ui.close();
                                }
                            });
                        if selected != current_v {
                            let mut days = self.cfg.days;
                            days[i] = selected;
                            self.custom_days[i] = selected;
                            next_retention = Some(days);
                        }

                        if is_custom {
                            ui.add_space(6.);
                            let drag = ui.add_sized(
                                vec2(68., CONTROL_H),
                                DragValue::new(&mut self.custom_days[i])
                                    .range(1..=36500)
                                    .speed(0.5)
                                    .suffix(" 天"),
                            );
                            if (drag.drag_stopped() || drag.lost_focus())
                                && self.custom_days[i] != current_v
                            {
                                let mut days = self.cfg.days;
                                days[i] = self.custom_days[i];
                                next_retention = Some(days);
                            }
                        }

                        ui.add_space(8.);
                        pill_badge_min(ui, p.surface_alt, p.sub, &format!("{count} 条"), 54.);
                    });
                });
            }
        });

        ui.label(
            RichText::new(
                "按本地自然日保留（含今日）。缩短期限、切换为「不保存」或清理前会列出受影响范围并请求确认。",
            )
            .font(font_regular(12.5))
            .color(p.muted),
        );

        if request_compact {
            match self.compact_db() {
                Ok(()) => {
                    self.error.clear();
                    self.notice = "数据库已压缩整理".into();
                    self.saved_at = Some(Instant::now());
                    self.dirty = true;
                }
                Err(e) => self.error = format!("整理数据库失败：{e}"),
            }
        }
        if let Some(days) = next_retention {
            self.apply_retention_change(ui.ctx(), days);
        }
    }

    fn tab_about(&mut self, ui: &mut Ui, p: Palette) {
        let mut open_data_dir = false;

        card(p)
            .inner_margin(Margin::symmetric(20, 18))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    if let Some(logo) = &self.logo {
                        let (r, _) = ui.allocate_exact_size(vec2(52., 52.), Sense::hover());
                        ui.painter().image(
                            logo.id(),
                            r,
                            Rect::from_min_max(Pos2::ZERO, pos2(1., 1.)),
                            Color32::WHITE,
                        );
                        ui.add_space(8.);
                    }
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 4.;
                        ui.horizontal(|ui| {
                            ui.label(rich_bold("ClashFlux", 21.));
                            pill_badge(
                                ui,
                                p.selected,
                                p.blue,
                                concat!("v", env!("CARGO_PKG_VERSION")),
                            );
                            pill_badge(
                                ui,
                                p.green.gamma_multiply(if p.dark { 0.18 } else { 0.11 }),
                                p.green,
                                "MIT License",
                            );
                        });
                        ui.label(
                            RichText::new(
                                "轻量级本地桌面流量监控工具 · 适配 Clash Verge 与 Mihomo",
                            )
                            .font(font_regular(13.5))
                            .color(p.sub),
                        );
                        ui.horizontal(|ui| {
                            ui.hyperlink_to(
                                RichText::new(env!("CARGO_PKG_REPOSITORY"))
                                    .font(font_mono(12.5))
                                    .color(p.blue),
                                env!("CARGO_PKG_REPOSITORY"),
                            );
                            ui.label(RichText::new("·").font(font_regular(12.5)).color(p.muted));
                            ui.hyperlink_to(
                                RichText::new("查看发布页 (Releases)")
                                    .font(font_medium(12.5))
                                    .color(p.blue),
                                concat!(env!("CARGO_PKG_REPOSITORY"), "/releases"),
                            );
                        });
                    });
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if secondary_button(ui, p, "打开数据目录").clicked() {
                            open_data_dir = true;
                        }
                    });
                });
            });
        ui.add_space(8.);

        setting_group(ui, p, "统计口径与隐私说明", |ui| {
            let notes = [
                (
                    "统计口径分开展示",
                    "网卡全局流量与 Clash 代理 / 直连流量存在重叠，不可直接相加；所有容量单位按 1024 进制换算。",
                ),
                (
                    "连接快照估算机制",
                    "每秒采样本地控制接口，短连接、内核重启或系统休眠可能存在少量漏计；套餐用量以服务商统计为准。",
                ),
                (
                    "完全本地化零遥测",
                    "统计数据仅保存在程序同级 data 目录的 SQLite 中，不上传任何遥测信息，凭据使用 Windows DPAPI 加密。",
                ),
            ];
            for (idx, (title, desc)) in notes.into_iter().enumerate() {
                if idx > 0 {
                    row_divider(ui, p);
                }
                Frame::new()
                    .inner_margin(Margin::symmetric(0, 12))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.spacing_mut().item_spacing.y = 3.;
                        ui.label(RichText::new(title).font(font_medium(14.)).color(p.text));
                        ui.add(
                            Label::new(RichText::new(desc).font(font_regular(13.)).color(p.sub))
                                .wrap(),
                        );
                    });
            }
        });

        if open_data_dir && let Some(dir) = self.path.parent() {
            crate::platform::open_folder(dir);
        }
    }

    fn confirm_cleanup(&mut self, ui: &mut Ui, p: Palette, i: usize) {
        let mut answer = None;
        let pending_cfg = self.pending_days.map(|days| {
            let mut c = self.cfg.clone();
            c.days = days;
            c
        });

        let modal = Modal::new(Id::unique("cleanup_confirm_modal"))
            .frame(
                Frame::new()
                    .fill(p.panel)
                    .corner_radius(14)
                    .stroke(Stroke::new(1., p.edge))
                    .shadow(Shadow {
                        offset: [0, 10],
                        blur: 28,
                        spread: 0,
                        color: Color32::from_black_alpha(if p.dark { 140 } else { 42 }),
                    })
                    .inner_margin(22),
            )
            .show(ui.ctx(), |ui| {
                ui.set_min_width(370.);
                ui.set_max_width(440.);
                ui.spacing_mut().item_spacing.y = 10.;
                ui.horizontal(|ui| {
                    let (icon_r, _) = ui.allocate_exact_size(vec2(32., 32.), Sense::hover());
                    ui.painter().rect_filled(
                        icon_r,
                        9,
                        p.danger.gamma_multiply(if p.dark { 0.18 } else { 0.11 }),
                    );
                    warning_triangle(ui.painter(), icon_r.center(), 8.5, p.danger);
                    ui.label(rich_bold("确认清理本地记录", 17.5));
                });

                Frame::new()
                    .fill(p.surface_alt)
                    .corner_radius(9)
                    .inner_margin(Margin::symmetric(12, 10))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.spacing_mut().item_spacing.y = 4.;
                        if i < 6 {
                            ui.label(
                                RichText::new(format!(
                                    "将清理「{}」的全部现有记录。",
                                    DIMENSIONS[i]
                                ))
                                .font(font_medium(13.5))
                                .color(p.text),
                            );
                        } else if let Some(ref cand) = pending_cfg {
                            for line in store::affected(Local::now().date_naive(), &self.cfg, cand)
                            {
                                ui.label(
                                    RichText::new(format!("·  {line}"))
                                        .font(font_regular(13.5))
                                        .color(p.text),
                                );
                            }
                        }
                        if i == 1
                            || i == 2
                            || (i == 6
                                && pending_cfg.as_ref().is_some_and(|cand| {
                                    [1, 2].iter().any(|j| self.cfg.days[*j] != cand.days[*j])
                                }))
                        {
                            ui.label(
                                RichText::new("相应日期的应用与网站关联记录也将一并移除。")
                                    .font(font_regular(12.5))
                                    .color(p.sub),
                            );
                        }
                    });

                status_banner(
                    ui,
                    p,
                    p.warn,
                    "删除后无法恢复。取消将完整保留现有设置和记录。",
                );

                ui.add_space(2.);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui
                        .add(
                            Button::new(
                                RichText::new("确认清理")
                                    .font(font_medium(13.))
                                    .color(Color32::WHITE),
                            )
                            .fill(p.danger)
                            .stroke(Stroke::NONE)
                            .corner_radius(8)
                            .min_size(vec2(88., CONTROL_H)),
                        )
                        .on_hover_cursor(CursorIcon::PointingHand)
                        .clicked()
                    {
                        answer = Some(true);
                    }
                    if ui
                        .add(
                            Button::new(RichText::new("取消").font(font_medium(13.)).color(p.text))
                                .fill(p.panel)
                                .stroke(Stroke::new(1., p.edge))
                                .corner_radius(8)
                                .min_size(vec2(80., CONTROL_H)),
                        )
                        .on_hover_cursor(CursorIcon::PointingHand)
                        .clicked()
                    {
                        answer = Some(false);
                    }
                });
            });
        if modal.should_close() && answer.is_none() {
            answer = Some(false);
        }
        if let Some(yes) = answer {
            self.confirm = None;
            let pending_days = self.pending_days.take();
            if yes {
                if i == 6 {
                    if let Some(days) = pending_days {
                        let mut next = self.edit.clone();
                        next.days = days;
                        self.apply_config(Some(ui.ctx()), next, None, "已清理并自动保存");
                    }
                } else {
                    match self.clear_records(i) {
                        Ok(()) => {
                            self.notice = "已清理所选记录".into();
                            self.saved_at = Some(Instant::now());
                            self.dirty = true;
                        }
                        Err(e) => self.error = e.to_string(),
                    }
                }
            } else if i == 6 {
                self.custom_days = self.cfg.days;
            }
        }
    }
}

/// High-fidelity live preview synchronized with the real Win32 layered Taskbar & Floating renderers.
fn widget_preview(ui: &mut Ui, p: Palette, w: &crate::model::Widget, floating: bool) {
    ui.horizontal(|ui| {
        ui.label(
            RichText::new("实时效果预览")
                .font(font_medium(12.5))
                .color(p.sub),
        );
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.label(
                RichText::new(format!("{}  ·  {} px", w.font, w.size))
                    .font(font_regular(12.))
                    .color(p.muted),
            );
        });
    });
    ui.add_space(6.);

    let fmt_split = |bytes_s: u64| -> (String, String) {
        let raw = match w.unit {
            1 => format!("{:.1} KB/s", bytes_s as f64 / 1024.),
            2 => format!("{:.2} MB/s", bytes_s as f64 / 1048576.),
            _ => speed(bytes_s),
        };
        let (n, u) = raw.split_once(' ').unwrap_or((raw.as_str(), ""));
        (n.to_owned(), u.to_owned())
    };

    let both = (w.items[0] || w.items[1]) && (w.items[2] || w.items[3]);
    let samples = [
        (
            Some(false),
            if both { "代" } else { "" },
            fmt_split(8_830_000),
        ),
        (
            Some(true),
            if both { "代" } else { "" },
            fmt_split(1_420_000),
        ),
        (Some(false), "全", fmt_split(9_650_000)),
        (Some(true), "全", fmt_split(1_580_000)),
        (None, "日", ("3.26".into(), "GB".into())),
        (None, "月", ("68.50".into(), "GB".into())),
        (None, "余", ("31.50".into(), "GB".into())),
    ];
    let mut rows = Vec::new();
    for (i, (arrow, tag, (num, unit))) in samples.into_iter().enumerate() {
        if w.items[i] {
            let [r, g, b] = w.colors[i % 2];
            rows.push((arrow, tag, num, unit, rgb(r, g, b)));
        }
    }
    let has_spark = w.items[0..4].iter().any(|v| *v);

    let preview_h = if floating {
        (rows.len().max(2) as f32 * 22. + 22.).clamp(68., 138.)
    } else {
        52.
    };
    let (canvas, _) = ui.allocate_exact_size(vec2(ui.available_width(), preview_h), Sense::hover());
    let painter = ui.painter();
    painter.rect(
        canvas,
        10,
        if p.dark {
            rgb(14, 18, 28)
        } else {
            rgb(232, 237, 248)
        },
        Stroke::new(1., p.edge_subtle),
        StrokeKind::Inside,
    );

    let font_size = (w.size as f32).clamp(11., 15.5);
    let paint_preview_row = |painter: &Painter,
                             x0: f32,
                             cy: f32,
                             arrow: Option<bool>,
                             tag: &str,
                             num: &str,
                             unit: &str,
                             accent: Color32,
                             num_c: Color32,
                             unit_c: Color32,
                             sz: f32| {
        let mut x = x0;
        if !tag.is_empty() {
            let tr = left(painter, pos2(x, cy), tag, font_medium(sz * 0.78), unit_c);
            x = tr.right() + 2.;
        }
        if let Some(up) = arrow {
            let st = Stroke::new(1.5, accent);
            let ac = pos2(x + 4.5, cy);
            if up {
                painter.line_segment([ac + vec2(0., 4.2), ac + vec2(0., -4.2)], st);
                painter.add(Shape::line(
                    vec![
                        ac + vec2(-3., -1.2),
                        ac + vec2(0., -4.2),
                        ac + vec2(3., -1.2),
                    ],
                    st,
                ));
            } else {
                painter.line_segment([ac + vec2(0., -4.2), ac + vec2(0., 4.2)], st);
                painter.add(Shape::line(
                    vec![ac + vec2(-3., 1.2), ac + vec2(0., 4.2), ac + vec2(3., 1.2)],
                    st,
                ));
            }
            x += 12.;
        } else {
            painter.circle_filled(pos2(x + 3.5, cy), 2.5, accent);
            x += 10.;
        }
        let nr = left(painter, pos2(x, cy), num, font_semibold(sz), num_c);
        if !unit.is_empty() {
            left(
                painter,
                pos2(nr.right() + 3.5, cy + 1.2),
                unit,
                font_medium(sz * 0.76),
                unit_c,
            );
        }
    };

    if floating {
        let light_pill = !p.dark;
        let pill_w = if has_spark { 244.0_f32 } else { 142.0_f32 }.min(canvas.width() - 24.);
        let pill_h = (canvas.height() - 16.).max(52.);
        let pill = Rect::from_center_size(canvas.center(), vec2(pill_w, pill_h));
        painter.add(
            Shadow {
                offset: [0, 3],
                blur: 10,
                spread: 0,
                color: Color32::from_black_alpha(if light_pill { 26 } else { 85 }),
            }
            .as_shape(pill, CornerRadius::same(12)),
        );
        painter.rect(
            pill,
            12,
            if light_pill {
                Color32::from_rgba_unmultiplied(252, 253, 255, 245)
            } else {
                rgb(23, 30, 44)
            },
            Stroke::new(
                1.,
                if light_pill {
                    Color32::from_rgba_unmultiplied(15, 23, 42, 34)
                } else {
                    Color32::from_rgba_unmultiplied(255, 255, 255, 42)
                },
            ),
            StrokeKind::Inside,
        );
        let num_c = if light_pill {
            rgb(16, 24, 43)
        } else {
            rgb(244, 247, 254)
        };
        let unit_c = if light_pill {
            rgb(92, 107, 136)
        } else {
            rgb(152, 167, 194)
        };
        let count = rows.len().max(1);
        let row_h = (pill.height() - 14.) / count as f32;
        for (idx, (arrow, tag, num, unit, accent)) in rows.iter().enumerate() {
            paint_preview_row(
                painter,
                pill.left() + 14.,
                pill.top() + 7. + (idx as f32 + 0.5) * row_h,
                *arrow,
                tag,
                num,
                unit,
                *accent,
                num_c,
                unit_c,
                font_size * 0.92,
            );
        }

        if has_spark {
            let sep_x = pill.right() - 96.;
            painter.vline(
                sep_x,
                (pill.top() + 9.)..=(pill.bottom() - 9.),
                Stroke::new(
                    1.,
                    if light_pill {
                        Color32::from_rgba_unmultiplied(15, 23, 42, 22)
                    } else {
                        Color32::from_rgba_unmultiplied(255, 255, 255, 22)
                    },
                ),
            );
            let chart = Rect::from_min_max(
                pos2(sep_x + 10., pill.top() + 10.),
                pos2(pill.right() - 12., pill.bottom() - 10.),
            );
            let [dr, dg, db] = w.colors[0];
            let [ur, ug, ub] = w.colors[1];
            let down_pts = [0.22, 0.36, 0.28, 0.58, 0.78, 0.62, 0.86, 0.72, 0.66, 0.80];
            let up_pts = [0.12, 0.18, 0.14, 0.22, 0.26, 0.20, 0.28, 0.22, 0.19, 0.24];
            for (pts, col, top_a) in [
                (down_pts, rgb(dr, dg, db), 0.26),
                (up_pts, rgb(ur, ug, ub), 0.18),
            ] {
                let poly: Vec<Pos2> = pts
                    .iter()
                    .enumerate()
                    .map(|(k, v)| {
                        pos2(
                            chart.left() + k as f32 / (pts.len() - 1) as f32 * chart.width(),
                            chart.bottom() - v * chart.height(),
                        )
                    })
                    .collect();
                let mut mesh = Mesh::default();
                for (k, &pt) in poly.iter().enumerate() {
                    let v0 = mesh.vertices.len() as u32;
                    mesh.colored_vertex(pt, col.gamma_multiply(top_a));
                    mesh.colored_vertex(pos2(pt.x, chart.bottom()), col.gamma_multiply(0.01));
                    if k > 0 {
                        mesh.add_triangle(v0 - 2, v0 - 1, v0);
                        mesh.add_triangle(v0 - 1, v0 + 1, v0);
                    }
                }
                painter.add(Shape::mesh(mesh));
                painter.add(Shape::line(poly.clone(), Stroke::new(1.7, col)));
                if let Some(&tip) = poly.last() {
                    painter.circle_filled(tip, 4., col.gamma_multiply(0.24));
                    painter.circle_filled(tip, 2.2, col);
                }
            }
        }
    } else {
        let bar_r = Rect::from_min_max(
            pos2(canvas.left() + 10., canvas.bottom() - 42.),
            pos2(canvas.right() - 10., canvas.bottom() - 6.),
        );
        painter.rect(
            bar_r,
            8,
            rgb(24, 30, 44),
            Stroke::new(1., rgb(50, 62, 84)),
            StrokeKind::Inside,
        );
        let cols = rows.len().div_ceil(2).max(1);
        let col_w = 104.0_f32;
        let start_x = (bar_r.right() - 64. - cols as f32 * col_w).max(bar_r.left() + 14.);
        // Only draw center taskbar app dots when they won't overlap multi-column metrics.
        let icons_right = bar_r.center().x + 48.;
        if icons_right < start_x - 16. {
            let mid_x = bar_r.center().x - 30.;
            for (k, c) in [
                (0, rgb(66, 152, 255)),
                (1, rgb(92, 108, 138)),
                (2, rgb(228, 180, 66)),
                (3, rgb(76, 194, 162)),
            ] {
                let ic = pos2(mid_x + k as f32 * 22., bar_r.center().y);
                painter.rect_filled(
                    Rect::from_center_size(ic, Vec2::splat(13.)),
                    3.5,
                    c.gamma_multiply(0.85),
                );
            }
        }
        right_font(
            painter,
            pos2(bar_r.right() - 14., bar_r.center().y),
            "14:30",
            font_regular(11.5),
            rgb(196, 206, 224),
        );
        for (idx, (arrow, tag, num, unit, accent)) in rows.iter().enumerate() {
            let col = idx / 2;
            let row = idx % 2;
            let x = start_x + col as f32 * col_w;
            let y = bar_r.top() + if row == 0 { 10.5 } else { 25.5 };
            paint_preview_row(
                painter,
                x,
                y,
                *arrow,
                tag,
                num,
                unit,
                *accent,
                rgb(248, 250, 252),
                rgb(186, 198, 218),
                font_size * 0.88,
            );
        }
    }
}
