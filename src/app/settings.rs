use super::*;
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

    fn save(&mut self, ctx: &Context) {
        let mut cfg = self.edit.clone();
        cfg.endpoint = cfg.endpoint.trim().to_owned();
        let next = if self.forget || cfg.endpoint.is_empty() {
            Some(String::new())
        } else if self.secret.is_empty() {
            if cfg.endpoint != self.cfg.endpoint {
                Some(String::new())
            } else {
                None
            }
        } else {
            Some(self.secret.clone())
        };
        if let Err(e) = self.commit(cfg, next.as_deref()) {
            self.error = e.to_string();
            return;
        }
        theme(ctx, self.cfg.theme);
        self.edit = self.cfg.clone();
        self.notice = "设置已保存".into();
        self.error.clear();
        self.secret.clear();
        self.forget = false;
    }
    pub(super) fn settings(&mut self, ui: &mut Ui, p: Palette) {
        let tabs = [
            "常规",
            "Clash 连接",
            "任务栏",
            "悬浮窗",
            "流量提醒",
            "数据管理",
            "关于",
        ];
        let width = ui.available_width() / tabs.len() as f32;
        segment(ui, p, &mut self.selected_set, &tabs, width);
        ui.add_space(4.);
        ScrollArea::vertical()
            .auto_shrink([false, false])
            .max_height((ui.available_height() - 56.).max(120.))
            .id_salt(("settings", self.selected_set))
            .show(ui, |ui| self.settings_content(ui, p));
        let modified = self.edit != self.cfg || !self.secret.is_empty() || self.forget;
        if modified && self.notice == "设置已保存" {
            self.notice.clear();
        }
        ui.separator();
        ui.horizontal(|ui| {
            if ui
                .add_enabled(
                    modified,
                    Button::new(RichText::new("保存设置").color(Color32::WHITE))
                        .min_size(vec2(106., 34.))
                        .fill(BLUE)
                        .stroke(Stroke::NONE),
                )
                .clicked()
            {
                if store::affected(Local::now().date_naive(), &self.cfg, &self.edit).is_empty() {
                    self.save(ui.ctx());
                } else {
                    self.confirm = Some(6)
                }
            }
            if ui.add_enabled(modified, Button::new("撤销更改")).clicked() {
                self.edit = self.cfg.clone();
                self.forget = false;
                self.secret.clear();
                self.error.clear();
                self.notice.clear();
            }
            if modified {
                ui.colored_label(p.sub, "有未保存的更改");
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui.button("退出监测").clicked() {
                    self.quit = true;
                    ui.ctx().send_viewport_cmd(ViewportCommand::Close);
                }
            });
        });
        if let Some(i) = self.confirm {
            self.confirm_cleanup(ui, i);
        }
    }

    fn settings_content(&mut self, ui: &mut Ui, p: Palette) {
        box_frame(p).inner_margin(20).show(ui, |ui| {
            ui.set_width(ui.available_width());
            let titles = [
                "外观与网卡",
                "本机控制接口",
                "任务栏显示",
                "桌面悬浮窗",
                "提醒条件",
                "记录与保留期限",
                "ClashFlux",
            ];
            ui.label(rich(titles[self.selected_set], 18.));
            ui.add_space(4.);
            match self.selected_set {
                0 => {
                    ui.horizontal(|ui| {
                        setting_label(ui, "界面主题");
                        segment(
                            ui,
                            p,
                            &mut self.edit.theme,
                            &["跟随系统", "浅色", "深色"],
                            94.,
                        );
                    });
                    let s = self.worker.state.lock().unwrap();
                    ui.horizontal(|ui| {
                        setting_label(ui, "统计网卡");
                        let name = if self.edit.adapter.is_empty() {
                            "自动选择"
                        } else {
                            &self.edit.adapter
                        };
                        ComboBox::from_id_salt("nic")
                            .selected_text(name)
                            .width(282.)
                            .truncate()
                            .show_ui(ui, |ui| {
                                ui.selectable_value(
                                    &mut self.edit.adapter,
                                    String::new(),
                                    "自动选择",
                                );
                                for n in &s.names {
                                    ui.selectable_value(&mut self.edit.adapter, n.clone(), n);
                                }
                            });
                    });
                    ui.horizontal(|ui| {
                        setting_label(ui, "当前网卡");
                        ui.colored_label(
                            p.sub,
                            if s.adapter.is_empty() {
                                "网卡不可用"
                            } else {
                                &s.adapter
                            },
                        );
                    });
                    drop(s);
                    if cfg!(windows) {
                        ui.separator();
                        ui.label(rich("启动与后台运行", 18.));
                        ui.columns(2, |cols| {
                            cols[0].checkbox(&mut self.edit.tray, "显示系统托盘图标");
                            cols[0].checkbox(&mut self.edit.background, "关闭主窗口后继续后台监测");
                            cols[1].checkbox(&mut self.edit.autostart, "登录 Windows 时自动启动");
                            cols[1].checkbox(&mut self.edit.hidden, "启动时隐藏主窗口");
                        });
                        ui.colored_label(
                            p.sub,
                            "隐藏窗口后，再次打开程序即可唤回。自启项仅对当前用户生效。",
                        );
                    }
                }
                1 => {
                    let s = self.worker.state.lock().unwrap();
                    if !s.transport.is_empty() {
                        ui.colored_label(p.sub, format!("当前连接方式    {}", s.transport));
                    }
                    if !s.status.is_empty() {
                        ui.colored_label(WARN, &s.status);
                    }
                    drop(s);
                    ui.label("控制接口地址");
                    ui.add(
                        TextEdit::singleline(&mut self.edit.endpoint)
                            .margin(Margin::symmetric(10, 7))
                            .desired_width(355.)
                            .hint_text("留空自动识别 Clash Verge / Mihomo"),
                    );
                    ui.colored_label(
                        p.sub,
                        "仅支持本机 HTTP，例如 127.0.0.1:9090。请勿填写代理端口或订阅链接。",
                    );
                    ui.add_enabled_ui(!self.edit.endpoint.trim().is_empty(), |ui| {
                        ui.label("控制接口 Secret");
                        ui.add_enabled(
                            !self.forget,
                            TextEdit::singleline(&mut self.secret)
                                .margin(Margin::symmetric(10, 7))
                                .desired_width(355.)
                                .password(true)
                                .hint_text("地址未变时留空保留原值"),
                        );
                        ui.checkbox(&mut self.forget, "移除已保存的凭据");
                    });
                    ui.colored_label(
                        p.sub,
                        "Windows 仅使用当前用户的 DPAPI 保存凭据，切换地址后需要重新输入。",
                    );
                    ui.colored_label(p.sub, "订阅信息只读取本地 Clash Verge 缓存。");
                }
                2 | 3 => {
                    if cfg!(windows) {
                        if self.selected_set == 2 {
                            ui.checkbox(&mut self.edit.taskbar, "在任务栏显示");
                            widgets(ui, &mut self.edit.bar, p);
                        } else {
                            ui.checkbox(&mut self.edit.floating, "显示置顶悬浮窗");
                            widgets(ui, &mut self.edit.float, p);
                            ui.colored_label(p.sub, "按住可拖动，双击打开主窗口，右键显示菜单。");
                        }
                    } else {
                        ui.label("此组件在 Windows 版提供。");
                    }
                }
                4 => {
                    ui.colored_label(
                        p.sub,
                        "启用后按已记录的用量判断。持续超限时只提醒一次，订阅提醒依赖本机缓存。",
                    );
                    for (i, label) in [
                        "每日代理用量",
                        "每月代理用量",
                        "单应用每日代理用量",
                        "套餐剩余比例",
                        "距离订阅到期",
                    ]
                    .iter()
                    .enumerate()
                    {
                        ui.push_id(i, |ui| {
                            ui.horizontal(|ui| {
                                ui.allocate_ui(vec2(194., 32.), |ui| {
                                    ui.checkbox(&mut self.edit.alerts[i], *label);
                                });
                                setting_label(ui, if i < 3 { "达到" } else { "低于或等于" });
                                let max = [100000., 100000., 100000., 100., 365.][i];
                                ui.add(
                                    DragValue::new(&mut self.edit.limits[i])
                                        .range(0.01..=max)
                                        .speed(0.1)
                                        .suffix([" GB", " GB", " GB", " %", " 天"][i]),
                                );
                            });
                        });
                    }
                    if self.edit.days[0] == 0 || self.edit.days[1] == 0 {
                        ui.colored_label(
                            WARN,
                            "停止保存流量或应用汇总后，对应的累计用量提醒不可用。",
                        );
                    }
                }
                5 => {
                    let size = [
                        self.path.clone(),
                        self.path.with_extension("sqlite-wal"),
                        self.path.with_extension("sqlite-shm"),
                    ]
                    .iter()
                    .filter_map(|f| f.metadata().ok())
                    .map(|m| m.len())
                    .sum();
                    ui.horizontal(|ui| {
                        ui.label(format!("本地数据库  {}", bytes(size)));
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if ui.button("恢复推荐设置").clicked() {
                                self.edit.days = Config::default().days;
                            }
                        });
                    });
                    ui.colored_label(p.sub, self.path.display().to_string());
                    ui.separator();
                    for (i, name) in DIMENSIONS.iter().enumerate() {
                        ui.push_id(i, |ui| {
                            ui.horizontal(|ui| {
                                ui.allocate_ui(vec2(124., 32.), |ui| {
                                    ui.label(*name);
                                });
                                ui.allocate_ui(vec2(88., 32.), |ui| {
                                    ui.colored_label(p.sub, format!("{} 条", self.counts[i]));
                                });
                                let v = &mut self.edit.days[i];
                                let label = |n: i32| match n {
                                    -1 => "永久".into(),
                                    0 => "不保存".into(),
                                    n => format!("{n} 天"),
                                };
                                ComboBox::from_id_salt("keep")
                                    .selected_text(label(*v))
                                    .width(112.)
                                    .show_ui(ui, |ui| {
                                        for n in [-1, 0, 1, 7, 30, 90, 180, 365] {
                                            ui.selectable_value(v, n, label(n));
                                        }
                                        if ui.button("自定义天数").clicked() {
                                            *v = (*v).max(2);
                                            ui.close();
                                        }
                                    });
                                if *v > 0 {
                                    ui.add(DragValue::new(v).range(1..=36500).suffix(" 天"));
                                }
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    if ui.button("清理记录").clicked() {
                                        self.confirm = Some(i);
                                    }
                                });
                            });
                        });
                    }
                    ui.colored_label(
                        p.sub,
                        "按本地自然日保留，含今天。清理应用或网站统计会一并清理对应的关联记录。",
                    );
                    ui.colored_label(
                        p.sub,
                        "关闭连接历史不影响实时列表。清理每日流量汇总会影响周、月和历史累计。",
                    );
                }
                _ => {
                    ui.label(concat!(
                        "版本 ",
                        env!("CARGO_PKG_VERSION"),
                        "   ·   本地流量监控工具"
                    ));
                    ui.separator();
                    ui.label("网卡与代理流量存在重叠，请分开查看。数据按 1024 进制换算。");
                    ui.label("按连接快照估算用量，短连接、休眠和停机可能漏计，套餐以服务商为准。");
                    ui.colored_label(p.sub, env!("CARGO_PKG_REPOSITORY"));
                }
            }
        });
    }

    fn confirm_cleanup(&mut self, ui: &mut Ui, i: usize) {
        let mut answer = None;
        let modal = Modal::new(Id::unique("cleanup")).show(ui.ctx(), |ui| {
            ui.set_min_width(340.);
            ui.label(rich("确认清理本地记录", 19.));
            if i < 6 {
                ui.label(format!("将清理「{}」的全部现有记录。", DIMENSIONS[i]));
            } else {
                for line in store::affected(Local::now().date_naive(), &self.cfg, &self.edit) {
                    ui.label(line);
                }
            }
            if i == 1
                || i == 2
                || (i == 6
                    && [1, 2]
                        .iter()
                        .any(|j| self.cfg.days[*j] != self.edit.days[*j]))
            {
                ui.label("相应日期的应用和网站关联记录也会移除。");
            }
            ui.colored_label(WARN, "删除后无法恢复。取消会保留现有设置和记录。");
            ui.horizontal(|ui| {
                if ui.button("取消").clicked() {
                    answer = Some(false)
                }
                if ui.button(RichText::new("确认清理").color(WARN)).clicked() {
                    answer = Some(true)
                }
            });
        });
        if modal.should_close() && answer.is_none() {
            answer = Some(false)
        }
        if let Some(yes) = answer {
            self.confirm = None;
            if yes {
                if i == 6 {
                    self.save(ui.ctx());
                } else {
                    match self.clear_records(i) {
                        Ok(()) => {
                            self.notice = "已清理所选记录".into();
                            self.dirty = true;
                        }
                        Err(e) => self.error = e.to_string(),
                    }
                }
            } else if i == 6 {
                self.edit.days = self.cfg.days;
            }
        }
    }
}
fn setting_label(ui: &mut Ui, title: &str) {
    ui.allocate_ui(vec2(95., 32.), |ui| {
        ui.label(title);
    });
}
fn widgets(ui: &mut Ui, w: &mut crate::model::Widget, p: Palette) {
    ui.separator();
    ui.label("显示项目");
    ui.horizontal_wrapped(|ui| {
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
            ui.checkbox(&mut w.items[i], *label);
        }
    });
    if !w.items.iter().any(|v| *v) {
        w.items[0] = true;
    }
    ui.add_space(7.);
    ui.horizontal(|ui| {
        setting_label(ui, "速度单位");
        segment(ui, p, &mut w.unit, &["自动", "KB/s", "MB/s"], 77.);
    });
    ui.horizontal(|ui| {
        setting_label(ui, "字体");
        ui.add(
            TextEdit::singleline(&mut w.font)
                .margin(Margin::symmetric(8, 7))
                .desired_width(145.),
        );
        ui.add(DragValue::new(&mut w.size).range(10..=22).suffix(" px"));
    });
    ui.horizontal(|ui| {
        setting_label(ui, "下载颜色");
        ui.color_edit_button_srgb(&mut w.colors[0]);
        ui.label("上传颜色");
        ui.color_edit_button_srgb(&mut w.colors[1]);
    });
}
