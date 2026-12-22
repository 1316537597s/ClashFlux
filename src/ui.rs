use eframe::egui::{epaint::text::VariationCoords, text::LayoutJob, *};

pub const BLUE: Color32 = Color32::from_rgb(45, 96, 240);
pub const WARN: Color32 = Color32::from_rgb(217, 119, 6);
pub const DANGER: Color32 = Color32::from_rgb(220, 53, 69);

pub const CONTROL_H: f32 = 32.0;
pub const BADGE_H: f32 = 22.0;
pub const HEADER_H: f32 = 34.0;

pub const fn rgb(r: u8, g: u8, b: u8) -> Color32 {
    Color32::from_rgb(r, g, b)
}

#[derive(Clone, Copy)]
pub struct Palette {
    pub dark: bool,
    pub bg: Color32,
    pub panel: Color32,
    pub surface_alt: Color32,
    pub rail: Color32,
    pub hover: Color32,
    pub selected: Color32,
    pub text: Color32,
    pub sub: Color32,
    pub muted: Color32,
    pub edge: Color32,
    pub edge_subtle: Color32,
    pub blue: Color32,
    pub green: Color32,
    pub warn: Color32,
    pub danger: Color32,
}

impl Palette {
    pub fn new(dark: bool) -> Self {
        if dark {
            Self {
                dark: true,
                bg: rgb(16, 21, 31),
                panel: rgb(24, 31, 45),
                surface_alt: rgb(32, 41, 58),
                rail: rgb(20, 27, 40),
                hover: rgb(34, 44, 64),
                selected: rgb(37, 58, 104),
                text: rgb(241, 245, 253),
                sub: rgb(164, 178, 204),
                muted: rgb(112, 128, 156),
                edge: rgb(48, 59, 81),
                edge_subtle: rgb(35, 44, 62),
                blue: rgb(104, 158, 255),
                green: rgb(52, 214, 174),
                warn: rgb(245, 166, 35),
                danger: rgb(248, 113, 113),
            }
        } else {
            Self {
                dark: false,
                bg: rgb(245, 247, 252),
                panel: Color32::WHITE,
                surface_alt: rgb(238, 242, 250),
                rail: rgb(236, 241, 252),
                hover: rgb(231, 237, 250),
                selected: rgb(221, 232, 255),
                text: rgb(18, 26, 46),
                sub: rgb(92, 107, 136),
                muted: rgb(138, 151, 177),
                edge: rgb(222, 229, 242),
                edge_subtle: rgb(235, 240, 249),
                blue: BLUE,
                green: rgb(0, 154, 120),
                warn: WARN,
                danger: DANGER,
            }
        }
    }

    pub fn card_shadow(self) -> Shadow {
        if self.dark {
            Shadow {
                offset: [0, 2],
                blur: 10,
                spread: 0,
                color: Color32::from_black_alpha(40),
            }
        } else {
            Shadow {
                offset: [0, 2],
                blur: 8,
                spread: 0,
                color: Color32::from_rgba_unmultiplied(15, 23, 42, 10),
            }
        }
    }

    pub fn pill_shadow(self) -> Shadow {
        if self.dark {
            Shadow {
                offset: [0, 1],
                blur: 4,
                spread: 0,
                color: Color32::from_black_alpha(55),
            }
        } else {
            Shadow {
                offset: [0, 1],
                blur: 4,
                spread: 0,
                color: Color32::from_rgba_unmultiplied(15, 23, 42, 16),
            }
        }
    }
}

fn read_font_blob(root: &str, file: &str) -> Option<epaint::text::Blob> {
    let path = if file.starts_with('/') {
        file.to_owned()
    } else {
        format!("{root}/Fonts/{file}")
    };
    crate::platform::font_blob(&path)
}

fn cjk_tweak(scale: f32, y_offset_factor: f32, wght: Option<f32>) -> FontTweak {
    let mut tweak = FontTweak {
        scale,
        y_offset_factor,
        hinting_target: epaint::text::HintingTarget::Smooth(epaint::text::SmoothHinting {
            light: true,
            symmetric_rendering: true,
            preserve_linear_metrics: true,
        }),
        ..Default::default()
    };
    if let Some(w) = wght {
        tweak.coords = VariationCoords::new([(b"wght", w)]);
    }
    tweak
}

fn latin_var_tweak(wght: f32, opsz: f32) -> FontTweak {
    FontTweak {
        coords: VariationCoords::new([(b"wght", wght), (b"opsz", opsz)]),
        hinting_target: epaint::text::HintingTarget::Smooth(epaint::text::SmoothHinting {
            light: true,
            symmetric_rendering: true,
            preserve_linear_metrics: true,
        }),
        ..Default::default()
    }
}

pub fn fonts(ctx: &Context) {
    let mut defs = FontDefinitions::default();
    let root = std::env::var("WINDIR").unwrap_or_else(|_| "C:\\Windows".into());

    let mut latin_weights: [Option<String>; 4] = [None, None, None, None];
    if let Some(blob) = read_font_blob(&root, "SegUIVar.ttf") {
        let specs = [
            ("ui_latin_400", 400.0, 20.0),
            ("ui_latin_500", 520.0, 20.0),
            ("ui_latin_600", 620.0, 22.0),
            ("ui_latin_700", 700.0, 26.0),
        ];
        for (i, (name, wght, opsz)) in specs.into_iter().enumerate() {
            defs.font_data.insert(
                name.into(),
                FontData::from_blob(blob.clone(), 0)
                    .tweak(latin_var_tweak(wght, opsz))
                    .into(),
            );
            latin_weights[i] = Some(name.into());
        }
    } else {
        let static_files = [
            ("ui_latin_400", "segoeui.ttf"),
            ("ui_latin_600", "seguisb.ttf"),
            ("ui_latin_700", "segoeuib.ttf"),
        ];
        let mut loaded = [false; 3];
        for (i, (name, file)) in static_files.into_iter().enumerate() {
            if let Some(blob) = read_font_blob(&root, file) {
                defs.font_data.insert(
                    name.into(),
                    FontData::from_blob(blob, 0)
                        .tweak(FontTweak {
                            hinting_target: epaint::text::HintingTarget::Smooth(
                                epaint::text::SmoothHinting {
                                    light: true,
                                    symmetric_rendering: true,
                                    preserve_linear_metrics: true,
                                },
                            ),
                            ..Default::default()
                        })
                        .into(),
                );
                loaded[i] = true;
            }
        }
        if loaded[0] {
            latin_weights[0] = Some("ui_latin_400".into());
        }
        if loaded[1] {
            latin_weights[1] = Some("ui_latin_600".into());
            latin_weights[2] = Some("ui_latin_600".into());
        } else if loaded[0] {
            latin_weights[1] = Some("ui_latin_400".into());
            latin_weights[2] = Some("ui_latin_400".into());
        }
        if loaded[2] {
            latin_weights[3] = Some("ui_latin_700".into());
        } else {
            latin_weights[3] = latin_weights[2].clone();
        }
        if !loaded[0] {
            if let Some(blob) = read_font_blob(
                &root,
                "/usr/share/fonts/truetype/ubuntu/Ubuntu[wdth,wght].ttf",
            ) {
                let specs = [
                    ("ui_latin_400", 400.0),
                    ("ui_latin_500", 500.0),
                    ("ui_latin_600", 600.0),
                    ("ui_latin_700", 700.0),
                ];
                for (i, (name, wght)) in specs.into_iter().enumerate() {
                    defs.font_data.insert(
                        name.into(),
                        FontData::from_blob(blob.clone(), 0)
                            .tweak(cjk_tweak(1.0, 0.0, Some(wght)))
                            .into(),
                    );
                    latin_weights[i] = Some(name.into());
                }
            } else if let Some(blob) =
                read_font_blob(&root, "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf")
            {
                defs.font_data.insert(
                    "ui_latin_400".into(),
                    FontData::from_blob(blob, 0)
                        .tweak(cjk_tweak(0.96, 0.0, None))
                        .into(),
                );
                latin_weights[0] = Some("ui_latin_400".into());
                latin_weights[1] = Some("ui_latin_400".into());
                if let Some(bold) = read_font_blob(
                    &root,
                    "/usr/share/fonts/truetype/dejavu/DejaVuSans-Bold.ttf",
                ) {
                    defs.font_data.insert(
                        "ui_latin_700".into(),
                        FontData::from_blob(bold, 0)
                            .tweak(cjk_tweak(0.96, 0.0, None))
                            .into(),
                    );
                    latin_weights[2] = Some("ui_latin_700".into());
                    latin_weights[3] = Some("ui_latin_700".into());
                } else {
                    latin_weights[2] = Some("ui_latin_400".into());
                    latin_weights[3] = Some("ui_latin_400".into());
                }
            }
        }
    }

    let mut cjk_weights: [Option<String>; 4] = [None, None, None, None];
    if let Some(blob) = read_font_blob(&root, "NotoSansSC-VF.ttf") {
        let specs = [
            ("ui_cjk_400", 400.0),
            ("ui_cjk_500", 500.0),
            ("ui_cjk_600", 600.0),
            ("ui_cjk_700", 700.0),
        ];
        for (i, (name, wght)) in specs.into_iter().enumerate() {
            defs.font_data.insert(
                name.into(),
                FontData::from_blob(blob.clone(), 0)
                    .tweak(cjk_tweak(0.95, -0.02, Some(wght)))
                    .into(),
            );
            cjk_weights[i] = Some(name.into());
        }
    } else if let Some(reg_blob) = read_font_blob(&root, "msyh.ttc") {
        defs.font_data.insert(
            "ui_cjk_400".into(),
            FontData::from_blob(reg_blob, 1)
                .tweak(cjk_tweak(0.96, -0.01, None))
                .into(),
        );
        cjk_weights[0] = Some("ui_cjk_400".into());
        cjk_weights[1] = Some("ui_cjk_400".into());
        if let Some(bold_blob) = read_font_blob(&root, "msyhbd.ttc") {
            defs.font_data.insert(
                "ui_cjk_700".into(),
                FontData::from_blob(bold_blob, 1)
                    .tweak(cjk_tweak(0.96, -0.01, None))
                    .into(),
            );
            cjk_weights[2] = Some("ui_cjk_700".into());
            cjk_weights[3] = Some("ui_cjk_700".into());
        } else {
            cjk_weights[2] = Some("ui_cjk_400".into());
            cjk_weights[3] = Some("ui_cjk_400".into());
        }
    } else if let Some(reg_blob) = read_font_blob(
        &root,
        "/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc",
    ) {
        // Index 2 in Noto Sans CJK TTC is Simplified Chinese (SC).
        defs.font_data.insert(
            "ui_cjk_400".into(),
            FontData::from_blob(reg_blob, 2)
                .tweak(cjk_tweak(0.95, 0.0, None))
                .into(),
        );
        cjk_weights[0] = Some("ui_cjk_400".into());
        let med_name = if let Some(med_blob) = read_font_blob(
            &root,
            "/usr/share/fonts/opentype/noto/NotoSansCJK-Medium.ttc",
        ) {
            defs.font_data.insert(
                "ui_cjk_500".into(),
                FontData::from_blob(med_blob, 2)
                    .tweak(cjk_tweak(0.95, 0.0, None))
                    .into(),
            );
            "ui_cjk_500"
        } else {
            "ui_cjk_400"
        };
        cjk_weights[1] = Some(med_name.into());
        if let Some(bold_blob) =
            read_font_blob(&root, "/usr/share/fonts/opentype/noto/NotoSansCJK-Bold.ttc")
        {
            defs.font_data.insert(
                "ui_cjk_700".into(),
                FontData::from_blob(bold_blob, 2)
                    .tweak(cjk_tweak(0.95, 0.0, None))
                    .into(),
            );
            cjk_weights[2] = Some("ui_cjk_700".into());
            cjk_weights[3] = Some("ui_cjk_700".into());
        } else {
            cjk_weights[2] = Some(med_name.into());
            cjk_weights[3] = Some(med_name.into());
        }
    } else if let Some(blob) =
        read_font_blob(&root, "/usr/share/fonts/truetype/wqy/wqy-microhei.ttc")
    {
        defs.font_data.insert(
            "ui_cjk_400".into(),
            FontData::from_blob(blob, 0)
                .tweak(cjk_tweak(0.96, 0.0, None))
                .into(),
        );
        cjk_weights = [
            Some("ui_cjk_400".into()),
            Some("ui_cjk_400".into()),
            Some("ui_cjk_400".into()),
            Some("ui_cjk_400".into()),
        ];
    }

    let mono_blob = read_font_blob(&root, "CascadiaMono.ttf")
        .or_else(|| read_font_blob(&root, "consola.ttf"))
        .or_else(|| read_font_blob(&root, "/usr/share/fonts/truetype/dejavu/DejaVuSansMono.ttf"))
        .or_else(|| read_font_blob(&root, "/usr/share/fonts/truetype/ubuntu/UbuntuMono-R.ttf"));
    if let Some(blob) = mono_blob {
        defs.font_data.insert(
            "ui_mono".into(),
            FontData::from_blob(blob, 0)
                .tweak(FontTweak {
                    scale: 0.96,
                    ..Default::default()
                })
                .into(),
        );
    }

    let base_fallbacks = defs
        .families
        .get(&FontFamily::Proportional)
        .cloned()
        .unwrap_or_default();

    let build_family = |idx: usize| {
        let mut chain = Vec::with_capacity(base_fallbacks.len() + 2);
        if let Some(ref l) = latin_weights[idx] {
            chain.push(l.clone());
        }
        if let Some(ref c) = cjk_weights[idx] {
            chain.push(c.clone());
        }
        for fb in &base_fallbacks {
            if !chain.contains(fb) {
                chain.push(fb.clone());
            }
        }
        chain
    };

    defs.families
        .insert(FontFamily::Proportional, build_family(0));
    defs.families
        .insert(FontFamily::Name("medium".into()), build_family(1));
    defs.families
        .insert(FontFamily::Name("semibold".into()), build_family(2));
    defs.families
        .insert(FontFamily::Name("bold".into()), build_family(3));

    let mut mono_chain = Vec::new();
    if defs.font_data.contains_key("ui_mono") {
        mono_chain.push("ui_mono".into());
    }
    if let Some(ref c) = cjk_weights[0] {
        mono_chain.push(c.clone());
    }
    if let Some(existing) = defs.families.get(&FontFamily::Monospace) {
        for fb in existing {
            if !mono_chain.contains(fb) {
                mono_chain.push(fb.clone());
            }
        }
    }
    defs.families.insert(FontFamily::Monospace, mono_chain);

    ctx.set_fonts(defs);

    for theme in [Theme::Dark, Theme::Light] {
        let p = Palette::new(theme == Theme::Dark);
        ctx.style_mut_of(theme, |s| {
            s.visuals.override_text_color = Some(p.text);
            s.visuals.selection.bg_fill = p.selected;
            s.visuals.selection.stroke = Stroke::new(1.2, p.blue);
            s.visuals.panel_fill = p.bg;
            s.visuals.window_fill = p.panel;
            s.visuals.window_stroke = Stroke::new(1., p.edge);
            s.visuals.window_corner_radius = 12.into();
            s.visuals.window_shadow = Shadow {
                offset: [0, 8],
                blur: 24,
                spread: 0,
                color: Color32::from_black_alpha(if p.dark { 110 } else { 32 }),
            };
            s.visuals.popup_shadow = Shadow {
                offset: [0, 4],
                blur: 14,
                spread: 0,
                color: Color32::from_black_alpha(if p.dark { 90 } else { 24 }),
            };
            s.visuals.menu_corner_radius = 10.into();
            s.visuals.extreme_bg_color = p.panel;
            s.visuals.faint_bg_color = p.surface_alt;
            s.visuals.weak_text_color = Some(p.sub);
            s.visuals.hyperlink_color = p.blue;
            s.visuals.text_edit_bg_color = Some(p.panel);

            let w = &mut s.visuals.widgets;
            w.noninteractive.bg_fill = p.panel;
            w.noninteractive.weak_bg_fill = p.surface_alt;
            w.noninteractive.bg_stroke = Stroke::new(1., p.edge_subtle);
            w.noninteractive.fg_stroke = Stroke::new(1., p.text);
            w.noninteractive.corner_radius = 8.into();

            w.inactive.bg_fill = p.surface_alt;
            w.inactive.weak_bg_fill = p.panel;
            w.inactive.bg_stroke = Stroke::new(1., p.edge);
            w.inactive.fg_stroke = Stroke::new(1.4, p.text);
            w.inactive.corner_radius = 8.into();
            w.inactive.expansion = 0.;

            w.hovered.bg_fill = p.hover;
            w.hovered.weak_bg_fill = p.hover;
            w.hovered.bg_stroke = Stroke::new(1., p.blue.gamma_multiply(0.75));
            w.hovered.fg_stroke = Stroke::new(1.5, p.text);
            w.hovered.corner_radius = 8.into();
            w.hovered.expansion = 0.;

            w.active.bg_fill = p.selected;
            w.active.weak_bg_fill = p.selected;
            w.active.bg_stroke = Stroke::new(1.2, p.blue);
            w.active.fg_stroke = Stroke::new(1.6, p.blue);
            w.active.corner_radius = 8.into();
            w.active.expansion = 0.;

            w.open.bg_fill = p.selected;
            w.open.weak_bg_fill = p.panel;
            w.open.bg_stroke = Stroke::new(1.2, p.blue);
            w.open.fg_stroke = Stroke::new(1.5, p.blue);
            w.open.corner_radius = 8.into();
            w.open.expansion = 0.;

            s.spacing.item_spacing = vec2(10., 10.);
            s.spacing.button_padding = vec2(12., 6.);
            s.spacing.interact_size.y = CONTROL_H;
            s.spacing.combo_height = 240.;
            s.spacing.scroll = style::ScrollStyle::floating();
            s.spacing.scroll.bar_width = 6.;
            s.spacing.scroll.floating_width = 5.;

            s.text_styles.insert(TextStyle::Body, font_regular(14.));
            s.text_styles.insert(TextStyle::Button, font_medium(13.5));
            s.text_styles.insert(TextStyle::Small, font_regular(12.));
            s.text_styles.insert(TextStyle::Heading, font_semibold(20.));
            s.text_styles.insert(TextStyle::Monospace, font_mono(13.));
        });
    }
}

pub fn font_regular(size: f32) -> FontId {
    FontId::proportional(size)
}

pub fn font_medium(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("medium".into()))
}

pub fn font_semibold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("semibold".into()))
}

pub fn font_bold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("bold".into()))
}

pub fn font_mono(size: f32) -> FontId {
    FontId::monospace(size)
}

pub fn rich(s: impl Into<String>, n: f32) -> RichText {
    RichText::new(s).font(font_semibold(n))
}

pub fn rich_bold(s: impl Into<String>, n: f32) -> RichText {
    RichText::new(s).font(font_bold(n))
}

pub fn left(p: &Painter, at: Pos2, s: impl ToString, font: FontId, c: Color32) -> Rect {
    p.text(at, Align2::LEFT_CENTER, s, font, c)
}

pub fn right(p: &Painter, at: Pos2, s: impl ToString, n: f32, c: Color32) {
    p.text(at, Align2::RIGHT_CENTER, s, font_regular(n), c);
}

pub fn right_font(p: &Painter, at: Pos2, s: impl ToString, f: FontId, c: Color32) {
    p.text(at, Align2::RIGHT_CENTER, s, f, c);
}

pub fn ellipsis(p: &Painter, r: Rect, s: &str, id: FontId, color: Color32) {
    let mut job = LayoutJob::simple_singleline(s.to_owned(), id, color);
    job.wrap = text::TextWrapping::truncate_at_width(r.width().max(1.));
    let galley = p.layout_job(job);
    p.galley(
        pos2(r.left(), r.center().y - galley.size().y * 0.5),
        galley,
        color,
    );
}

/// Strip trailing `.exe` visually for cleaner Fluent process display (tooltips keep original).
pub fn display_app_name(name: &str) -> &str {
    name.strip_suffix(".exe")
        .or_else(|| name.strip_suffix(".EXE"))
        .filter(|s| !s.is_empty())
        .unwrap_or(name)
}

/// Paints a numeric value with a smaller unit sharing a crisp typographic baseline,
/// returning the combined bounding rect.
pub fn metric(ui: &Ui, at: Pos2, s: &str, size: f32, p: Palette) -> Rect {
    let (num, unit) = s.split_once(' ').unwrap_or((s, ""));
    let painter = ui.painter();
    let num_galley = painter.layout_no_wrap(num.to_owned(), font_semibold(size), p.text);
    let num_pos = pos2(at.x, at.y - num_galley.size().y * 0.5);
    let mut bounds = Rect::from_min_size(num_pos, num_galley.size());
    painter.galley(num_pos, num_galley, p.text);
    if !unit.is_empty() {
        let unit_size = (size * 0.52).clamp(11.5, 15.);
        let unit_galley = painter.layout_no_wrap(unit.to_owned(), font_medium(unit_size), p.sub);
        let gap = (size * 0.22).clamp(4.5, 6.5);
        // Align on typographic baseline (~82% of line box height for Segoe UI).
        let unit_y = num_pos.y + (bounds.height() - unit_galley.size().y) * 0.82;
        let unit_pos = pos2(bounds.right() + gap, unit_y);
        let unit_rect = Rect::from_min_size(unit_pos, unit_galley.size());
        painter.galley(unit_pos, unit_galley, p.sub);
        bounds = bounds.union(unit_rect);
    }
    bounds
}

/// Allocates and paints a baseline-aligned metric inline inside normal horizontal/vertical layouts.
pub fn metric_inline(ui: &mut Ui, s: &str, size: f32, p: Palette) {
    let (num, unit) = s.split_once(' ').unwrap_or((s, ""));
    let num_g = ui
        .painter()
        .layout_no_wrap(num.to_owned(), font_semibold(size), p.text);
    let unit_size = (size * 0.58).clamp(11., 14.);
    let unit_g = if unit.is_empty() {
        None
    } else {
        Some(
            ui.painter()
                .layout_no_wrap(unit.to_owned(), font_medium(unit_size), p.sub),
        )
    };
    let gap = if unit_g.is_some() { 4.5 } else { 0. };
    let total_w = num_g.size().x + gap + unit_g.as_ref().map_or(0., |g| g.size().x);
    let h = num_g.size().y;
    let (rect, _) = ui.allocate_exact_size(vec2(total_w, h), Sense::hover());
    let num_pos = rect.left_top();
    let num_r_x = num_pos.x + num_g.size().x;
    ui.painter().galley(num_pos, num_g, p.text);
    if let Some(ug) = unit_g {
        let uy = num_pos.y + (h - ug.size().y) * 0.82;
        ui.painter().galley(pos2(num_r_x + gap, uy), ug, p.sub);
    }
}

pub fn card(p: Palette) -> Frame {
    Frame::new()
        .fill(p.panel)
        .corner_radius(12)
        .stroke(Stroke::new(1., p.edge))
        .shadow(p.card_shadow())
        .inner_margin(Margin::symmetric(18, 16))
}

pub fn table_frame(p: Palette) -> Frame {
    Frame::new()
        .fill(p.panel)
        .corner_radius(12)
        .stroke(Stroke::new(1., p.edge))
        .shadow(p.card_shadow())
        .inner_margin(Margin::ZERO)
}

/// Fixed-height horizontal toolbar row ensuring all controls share one exact centerline.
pub fn toolbar_row(ui: &mut Ui, content: impl FnOnce(&mut Ui)) {
    ui.allocate_ui_with_layout(
        vec2(ui.available_width(), CONTROL_H),
        Layout::left_to_right(Align::Center),
        |ui| {
            ui.set_min_height(CONTROL_H);
            content(ui);
        },
    );
}

pub fn empty_state(ui: &mut Ui, p: Palette, title: &str, subtitle: &str) {
    let h = if subtitle.is_empty() { 130. } else { 150. };
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), h), Sense::hover());
    let c = r.center() - vec2(0., if subtitle.is_empty() { 12. } else { 20. });
    let painter = ui.painter();
    painter.circle_filled(c, 22., p.surface_alt);
    painter.circle_stroke(c, 9., Stroke::new(1.6, p.muted));
    painter.line_segment(
        [c + vec2(-6., 6.), c + vec2(6., -6.)],
        Stroke::new(1.5, p.muted),
    );
    painter.text(
        c + vec2(0., 36.),
        Align2::CENTER_CENTER,
        title,
        font_medium(14.5),
        p.sub,
    );
    if !subtitle.is_empty() {
        painter.text(
            c + vec2(0., 56.),
            Align2::CENTER_CENTER,
            subtitle,
            font_regular(12.5),
            p.muted,
        );
    }
}

pub fn status_banner(ui: &mut Ui, p: Palette, color: Color32, text: &str) {
    Frame::new()
        .fill(color.gamma_multiply(if p.dark { 0.14 } else { 0.08 }))
        .stroke(Stroke::new(
            1.,
            color.gamma_multiply(if p.dark { 0.34 } else { 0.24 }),
        ))
        .corner_radius(9)
        .inner_margin(Margin::symmetric(12, 8))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal_top(|ui| {
                let (dot, _) = ui.allocate_exact_size(vec2(8., 16.), Sense::hover());
                ui.painter()
                    .circle_filled(pos2(dot.center().x, dot.top() + 8.5), 3.5, color);
                ui.add(
                    Label::new(RichText::new(text).font(font_regular(13.)).color(p.text)).wrap(),
                );
            });
        });
}

/// Exact-height pill badge (never stretches vertically inside horizontal or RTL rows).
pub fn pill_badge(ui: &mut Ui, fill: Color32, text_color: Color32, text: &str) -> Response {
    pill_badge_min(ui, fill, text_color, text, 0.)
}

pub fn pill_badge_min(
    ui: &mut Ui,
    fill: Color32,
    text_color: Color32,
    text: &str,
    min_w: f32,
) -> Response {
    let galley = ui
        .painter()
        .layout_no_wrap(text.to_owned(), font_medium(12.), text_color);
    let w = (galley.size().x + 18.).max(min_w);
    let (rect, resp) = ui.allocate_exact_size(vec2(w, BADGE_H), Sense::hover());
    if ui.is_rect_visible(rect) {
        ui.painter().rect_filled(rect, BADGE_H * 0.5, fill);
        ui.painter()
            .galley(rect.center() - galley.size() * 0.5, galley, text_color);
    }
    resp
}

/// Primary accent segmented control on page canvas (height = CONTROL_H).
pub fn segment(ui: &mut Ui, p: Palette, selected: &mut usize, labels: &[&str], width: f32) -> bool {
    segment_inner(ui, p, selected, labels, width, true, false)
}

/// Elevated soft segmented control on page canvas (height = CONTROL_H).
pub fn segment_soft(
    ui: &mut Ui,
    p: Palette,
    selected: &mut usize,
    labels: &[&str],
    width: f32,
) -> bool {
    segment_inner(ui, p, selected, labels, width, false, false)
}

/// Recessed soft segmented control inside elevated cards (height = CONTROL_H).
pub fn segment_card(
    ui: &mut Ui,
    p: Palette,
    selected: &mut usize,
    labels: &[&str],
    width: f32,
) -> bool {
    segment_inner(ui, p, selected, labels, width, false, true)
}

fn segment_inner(
    ui: &mut Ui,
    p: Palette,
    selected: &mut usize,
    labels: &[&str],
    width: f32,
    accent: bool,
    on_card: bool,
) -> bool {
    let mut changed = false;
    let total_w = width * labels.len() as f32 + 6.;
    let (r, container) = ui.allocate_exact_size(vec2(total_w, CONTROL_H), Sense::hover());
    let (track_fill, track_stroke) = if p.dark {
        if on_card {
            (rgb(16, 22, 33), p.edge_subtle)
        } else {
            (rgb(23, 30, 44), p.edge)
        }
    } else {
        (p.surface_alt, p.edge_subtle)
    };
    let pill_fill = if p.dark { rgb(44, 58, 86) } else { p.panel };
    let pill_border = if p.dark { rgb(74, 94, 130) } else { p.edge };
    ui.painter().rect(
        r,
        8.5,
        track_fill,
        Stroke::new(1., track_stroke),
        StrokeKind::Inside,
    );
    let inner = r.shrink(3.);
    for (i, label) in labels.iter().enumerate() {
        let slot = Rect::from_min_size(
            inner.min + vec2(i as f32 * width, 0.),
            vec2(width, inner.height()),
        );
        let resp = ui
            .interact(slot, container.id.with(i), Sense::click())
            .on_hover_cursor(CursorIcon::PointingHand);
        if resp.clicked() && *selected != i {
            *selected = i;
            changed = true;
            ui.ctx().request_repaint();
        }
        let active = *selected == i;
        if active {
            if accent {
                ui.painter().rect_filled(slot, 6., BLUE);
            } else {
                ui.painter()
                    .add(p.pill_shadow().as_shape(slot, CornerRadius::same(6)));
                ui.painter().rect(
                    slot,
                    6.,
                    pill_fill,
                    Stroke::new(1., pill_border),
                    StrokeKind::Inside,
                );
            }
        } else if resp.hovered() || resp.has_focus() {
            ui.painter()
                .rect_filled(slot, 6., p.hover.gamma_multiply(0.85));
        }
        let color = if active {
            if accent { Color32::WHITE } else { p.text }
        } else if resp.hovered() {
            p.text
        } else {
            p.sub
        };
        ui.painter().text(
            slot.center(),
            Align2::CENTER_CENTER,
            *label,
            if active {
                font_medium(13.)
            } else {
                font_regular(13.)
            },
            color,
        );
    }
    changed
}

/// Modern Fluent pill tab strip with icons for the Settings page.
pub fn pill_tabs(ui: &mut Ui, p: Palette, selected: &mut usize, labels: &[&str]) -> bool {
    let mut changed = false;
    let count = labels.len();
    let avail = ui.available_width();
    let pad = 4.;
    let item_w = ((avail - pad * 2.) / count as f32).max(1.);
    // Threshold per slot avoids icon disappearance when sidebar switches at 980px.
    let compact = item_w < 84.;
    let h = 38.;
    let (r, container) = ui.allocate_exact_size(vec2(avail, h), Sense::hover());
    let (track_fill, track_stroke) = if p.dark {
        (rgb(23, 30, 44), p.edge)
    } else {
        (p.surface_alt, p.edge_subtle)
    };
    let pill_fill = if p.dark { rgb(44, 58, 86) } else { p.panel };
    let pill_border = if p.dark { rgb(74, 94, 130) } else { p.edge };
    ui.painter().rect(
        r,
        10,
        track_fill,
        Stroke::new(1., track_stroke),
        StrokeKind::Inside,
    );
    let inner = r.shrink(pad);
    for (i, label) in labels.iter().enumerate() {
        let slot = Rect::from_min_size(
            inner.min + vec2(i as f32 * item_w, 0.),
            vec2(item_w, inner.height()),
        );
        let resp = ui
            .interact(slot, container.id.with(("tab", i)), Sense::click())
            .on_hover_cursor(CursorIcon::PointingHand);
        if resp.clicked() && *selected != i {
            *selected = i;
            changed = true;
            ui.ctx().request_repaint();
        }
        let active = *selected == i;
        if active {
            ui.painter()
                .add(p.pill_shadow().as_shape(slot, CornerRadius::same(7)));
            ui.painter().rect(
                slot,
                7,
                pill_fill,
                Stroke::new(1., pill_border),
                StrokeKind::Inside,
            );
        } else if resp.hovered() || resp.has_focus() {
            ui.painter()
                .rect_filled(slot, 7, p.hover.gamma_multiply(0.8));
        }

        let icon_color = if active { p.blue } else { p.sub };
        let text_color = if active || resp.hovered() {
            p.text
        } else {
            p.sub
        };
        let fid = if active {
            font_medium(if compact { 12.5 } else { 13. })
        } else {
            font_regular(if compact { 12.5 } else { 13. })
        };
        let galley = ui
            .painter()
            .layout_no_wrap((*label).to_owned(), fid, text_color);
        if compact {
            ui.painter()
                .galley(slot.center() - galley.size() * 0.5, galley, text_color);
        } else {
            let icon_w = 15.;
            let gap = 5.5;
            let total = icon_w + gap + galley.size().x;
            let start_x = slot.center().x - total * 0.5;
            setting_icon(
                ui.painter(),
                pos2(start_x + icon_w * 0.5, slot.center().y),
                i,
                icon_color,
            );
            ui.painter().galley(
                pos2(
                    start_x + icon_w + gap,
                    slot.center().y - galley.size().y * 0.5,
                ),
                galley,
                text_color,
            );
        }
    }
    changed
}

/// Animated Windows 11 Fluent 2 toggle switch.
pub fn toggle_switch(ui: &mut Ui, p: Palette, on: &mut bool) -> Response {
    let desired = vec2(42., 22.);
    let (rect, mut response) = ui.allocate_exact_size(desired, Sense::click());
    if response.clicked() {
        *on = !*on;
        response.mark_changed();
    }
    response = response.on_hover_cursor(CursorIcon::PointingHand);
    if ui.is_rect_visible(rect) {
        let how_on = ui.ctx().animate_bool_responsive(response.id, *on);
        let radius = rect.height() * 0.5;
        let hovered = response.hovered();
        let off_fill = if p.dark {
            if hovered {
                rgb(36, 46, 66)
            } else {
                rgb(24, 31, 45)
            }
        } else if hovered {
            p.hover
        } else {
            p.surface_alt
        };
        let on_fill = if hovered { rgb(63, 112, 248) } else { BLUE };
        let off_border = if p.dark {
            if hovered {
                rgb(118, 136, 168)
            } else {
                rgb(84, 99, 126)
            }
        } else {
            p.sub.gamma_multiply(if hovered { 0.85 } else { 0.55 })
        };
        let off_thumb = if p.dark { rgb(156, 172, 200) } else { p.sub };
        let bg = off_fill.lerp_to_gamma(on_fill, how_on);
        let border = off_border.lerp_to_gamma(on_fill, how_on);
        ui.painter().rect(
            rect,
            radius,
            bg,
            Stroke::new(1.2, border),
            StrokeKind::Inside,
        );

        let min_x = rect.left() + radius;
        let max_x = rect.right() - radius;
        let cx = lerp(min_x..=max_x, how_on);
        let thumb_r = lerp(6.2..=7.4, how_on) + if hovered { 0.4 } else { 0. };
        let thumb_color = off_thumb.lerp_to_gamma(Color32::WHITE, how_on);
        ui.painter()
            .circle_filled(pos2(cx, rect.center().y), thumb_r, thumb_color);
    }
    response
}

/// Selectable Fluent chip tag with checkmark when active (height = CONTROL_H).
pub fn chip_toggle(ui: &mut Ui, p: Palette, on: &mut bool, label: &str) -> Response {
    let active = *on;
    let fid = if active {
        font_medium(13.)
    } else {
        font_regular(13.)
    };
    let text_color = if active { p.blue } else { p.sub };
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_owned(), fid, text_color);
    let w = galley.size().x + if active { 36. } else { 24. };
    let (rect, mut resp) = ui.allocate_exact_size(vec2(w, CONTROL_H), Sense::click());
    if resp.clicked() {
        *on = !*on;
        resp.mark_changed();
    }
    resp = resp.on_hover_cursor(CursorIcon::PointingHand);
    if ui.is_rect_visible(rect) {
        let fill = if active {
            p.selected
        } else if resp.hovered() {
            p.hover
        } else {
            p.surface_alt
        };
        let stroke_color = if active {
            p.blue.gamma_multiply(0.75)
        } else if resp.hovered() {
            p.edge
        } else {
            p.edge_subtle
        };
        ui.painter().rect(
            rect,
            8,
            fill,
            Stroke::new(1., stroke_color),
            StrokeKind::Inside,
        );
        let mut text_x = rect.left() + 12.;
        if active {
            let c = pos2(rect.left() + 13.5, rect.center().y);
            ui.painter().add(Shape::line(
                vec![c + vec2(-3.8, 0.), c + vec2(-0.8, 3.), c + vec2(4.2, -3.)],
                Stroke::new(1.75, p.blue),
            ));
            text_x = rect.left() + 24.;
        }
        ui.painter().galley(
            pos2(text_x, rect.center().y - galley.size().y * 0.5),
            galley,
            if resp.hovered() && !active {
                p.text
            } else {
                text_color
            },
        );
    }
    resp
}

/// Exact 32px-tall rounded search input with magnifying glass, Fluent focus ring and clear button.
pub fn search_box(ui: &mut Ui, p: Palette, query: &mut String, hint: &str, width: f32) {
    let (rect, _) = ui.allocate_exact_size(vec2(width.max(120.), CONTROL_H), Sense::hover());
    let bg_idx = ui.painter().add(Shape::Noop);
    let inner = rect.shrink2(vec2(10., 0.));

    let mut focused = false;
    let mut hovered = rect.contains(ui.ctx().pointer_hover_pos().unwrap_or(Pos2::new(-1., -1.)));

    ui.scope_builder(
        UiBuilder::new()
            .max_rect(inner)
            .layout(Layout::left_to_right(Align::Center)),
        |ui| {
            ui.spacing_mut().item_spacing.x = 6.;
            ui.spacing_mut().interact_size.y = 20.;
            let (icon, _) = ui.allocate_exact_size(vec2(14., 20.), Sense::hover());
            let c = icon.center() - vec2(1., 1.);
            let icon_c = if focused { p.blue } else { p.muted };
            ui.painter().circle_stroke(c, 4.3, Stroke::new(1.4, icon_c));
            ui.painter().line_segment(
                [c + vec2(3.1, 3.1), c + vec2(6.2, 6.2)],
                Stroke::new(1.5, icon_c),
            );

            let clear_w = if query.is_empty() { 0. } else { 22. };
            let te_resp = ui.add(
                TextEdit::singleline(query)
                    .frame(Frame::NONE)
                    .font(font_regular(13.))
                    .margin(Margin::ZERO)
                    .align(Align2::LEFT_CENTER)
                    .hint_text(RichText::new(hint).font(font_regular(13.)).color(p.muted))
                    .desired_width((ui.available_width() - clear_w).max(50.)),
            );
            focused = te_resp.has_focus();
            hovered = hovered || te_resp.hovered();

            if !query.is_empty() {
                let (cr, rsp) = ui.allocate_exact_size(vec2(18., 18.), Sense::click());
                if rsp.hovered() {
                    ui.painter().circle_filled(cr.center(), 8., p.hover);
                }
                let x = cr.center();
                let st = Stroke::new(1.4, if rsp.hovered() { p.text } else { p.sub });
                ui.painter()
                    .line_segment([x + vec2(-3., -3.), x + vec2(3., 3.)], st);
                ui.painter()
                    .line_segment([x + vec2(3., -3.), x + vec2(-3., 3.)], st);
                if rsp.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                    query.clear();
                }
            }
        },
    );

    let stroke = if focused {
        Stroke::new(1.4, p.blue)
    } else if hovered {
        Stroke::new(1., p.blue.gamma_multiply(0.55))
    } else {
        Stroke::new(1., p.edge)
    };
    ui.painter()
        .set(bg_idx, Shape::rect_filled(rect, 8., p.panel));
    ui.painter()
        .rect_stroke(rect, 8., stroke, StrokeKind::Inside);
}

/// Compact 26×26 rounded swatch button backed by egui's native color editor popup.
pub fn color_swatch(ui: &mut Ui, rgb_val: &mut [u8; 3]) -> Response {
    ui.scope(|ui| {
        ui.spacing_mut().interact_size = vec2(26., 26.);
        ui.visuals_mut().widgets.inactive.corner_radius = 6.into();
        ui.visuals_mut().widgets.hovered.corner_radius = 6.into();
        ui.visuals_mut().widgets.active.corner_radius = 6.into();
        ui.color_edit_button_srgb(rgb_val)
            .on_hover_cursor(CursorIcon::PointingHand)
    })
    .inner
}

pub fn secondary_button(ui: &mut Ui, p: Palette, label: &str) -> Response {
    ui.add(
        Button::new(RichText::new(label).font(font_medium(13.)).color(p.text))
            .fill(p.panel)
            .stroke(Stroke::new(1., p.edge))
            .corner_radius(8)
            .min_size(vec2(0., CONTROL_H)),
    )
    .on_hover_cursor(CursorIcon::PointingHand)
}

pub fn danger_button(ui: &mut Ui, p: Palette, label: &str, filled: bool) -> Response {
    let (fill, stroke, text_c) = if filled {
        (p.danger, Stroke::NONE, Color32::WHITE)
    } else {
        (
            p.danger.gamma_multiply(if p.dark { 0.14 } else { 0.08 }),
            Stroke::new(1., p.danger.gamma_multiply(0.35)),
            p.danger,
        )
    };
    ui.add(
        Button::new(RichText::new(label).font(font_medium(13.)).color(text_c))
            .fill(fill)
            .stroke(stroke)
            .corner_radius(8)
            .min_size(vec2(0., CONTROL_H)),
    )
    .on_hover_cursor(CursorIcon::PointingHand)
}

/// Fluent Settings grouped card section with subtle semibold title.
pub fn setting_group(ui: &mut Ui, p: Palette, title: &str, content: impl FnOnce(&mut Ui)) {
    if !title.is_empty() {
        ui.add_space(3.);
        ui.label(RichText::new(title).font(font_semibold(12.5)).color(p.sub));
        ui.add_space(2.);
    }
    Frame::new()
        .fill(p.panel)
        .corner_radius(12)
        .stroke(Stroke::new(1., p.edge))
        .shadow(p.card_shadow())
        .inner_margin(Margin::symmetric(18, 2))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 0.;
            content(ui);
        });
    ui.add_space(8.);
}

pub fn row_divider(ui: &mut Ui, p: Palette) {
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 1.), Sense::hover());
    ui.painter()
        .hline(r.x_range(), r.center().y, Stroke::new(1., p.edge_subtle));
}

/// Standard Fluent Settings row: left title + subtitle, right-aligned interactive control.
pub fn setting_row(
    ui: &mut Ui,
    p: Palette,
    title: &str,
    desc: &str,
    divider: bool,
    control: impl FnOnce(&mut Ui),
) {
    if divider {
        row_divider(ui, p);
    }
    Frame::new()
        .inner_margin(Margin::symmetric(0, 10))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 1.5;
                    ui.label(RichText::new(title).font(font_medium(14.)).color(p.text));
                    if !desc.is_empty() {
                        ui.label(RichText::new(desc).font(font_regular(12.5)).color(p.sub));
                    }
                });
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    control(ui);
                });
            });
        });
}

pub fn progress(painter: &Painter, r: Rect, ratio: f32, p: Palette) {
    progress_colored(painter, r, ratio, p.blue, p);
}

pub fn progress_colored(painter: &Painter, r: Rect, ratio: f32, color: Color32, p: Palette) {
    let radius = r.height() * 0.5;
    painter.rect_filled(r, radius, p.surface_alt);
    if ratio > 0. {
        let w = (r.width() * ratio.clamp(0., 1.)).max(r.height());
        painter.rect_filled(
            Rect::from_min_size(r.min, vec2(w.min(r.width()), r.height())),
            radius,
            color,
        );
    }
}

pub fn globe(p: &Painter, center: Pos2, radius: f32, stroke: Stroke) {
    p.circle_stroke(center, radius, stroke);
    p.add(Shape::ellipse_stroke(
        center,
        vec2(radius * 0.44, radius),
        stroke,
    ));
    p.hline(center.x - radius..=center.x + radius, center.y, stroke);
}

pub fn warning_triangle(p: &Painter, center: Pos2, r: f32, color: Color32) {
    let st = Stroke::new(1.75, color);
    p.add(Shape::closed_line(
        vec![
            center + vec2(0., -r),
            center + vec2(r * 1.05, r * 0.82),
            center + vec2(-r * 1.05, r * 0.82),
        ],
        st,
    ));
    p.line_segment(
        [center + vec2(0., -r * 0.35), center + vec2(0., r * 0.22)],
        Stroke::new(1.8, color),
    );
    p.circle_filled(center + vec2(0., r * 0.52), 1.15, color);
}

pub fn nav_icon(p: &Painter, center: Pos2, page: usize, color: Color32) {
    let s = Stroke::new(1.65, color);
    let at = |x, y| center + vec2(x, y);
    match page {
        0 => {
            for (x, top) in [(-5.5, 1.5), (0., -7.5), (5.5, -3.)] {
                let r = Rect::from_min_max(at(x - 1.5, top), at(x + 1.5, 8.));
                p.rect_filled(r, 1.5, color);
            }
        }
        1 => {
            p.add(Shape::line(
                vec![
                    at(-9.5, 0.),
                    at(-4.5, 0.),
                    at(-2., -7.5),
                    at(2., 7.5),
                    at(4.5, 0.),
                    at(9.5, 0.),
                ],
                s,
            ));
        }
        2 => {
            for x in [-4.5, 4.5] {
                for y in [-4.5, 4.5] {
                    p.rect_stroke(
                        Rect::from_center_size(at(x, y), Vec2::splat(6.5)),
                        2,
                        s,
                        StrokeKind::Middle,
                    );
                }
            }
        }
        3 => globe(p, center, 8.5, s),
        4 => {
            p.circle_stroke(at(0., -5.5), 2.8, s);
            for side in [-1., 1.] {
                p.line_segment([at(side * 1.6, -3.2), at(side * 5.2, 3.2)], s);
                p.circle_stroke(at(side * 6.5, 5.5), 2.8, s);
            }
        }
        5 => {
            p.circle_stroke(center, 8.5, s);
            p.add(Shape::line(vec![at(0., -4.8), center, at(3.8, 2.)], s));
        }
        6 => {
            p.add(Shape::closed_line(
                vec![
                    at(-6.5, -8.),
                    at(6.5, -8.),
                    at(6.5, 8.5),
                    at(0., 4.5),
                    at(-6.5, 8.5),
                ],
                s,
            ));
        }
        _ => {
            p.circle_stroke(center, 6.2, s);
            p.circle_stroke(center, 2.5, s);
            for i in 0..8 {
                let v = Vec2::angled(std::f32::consts::FRAC_PI_4 * i as f32);
                p.line_segment(
                    [center + v * 6.4, center + v * 9.0],
                    Stroke::new(2.1, color),
                );
            }
        }
    }
}

pub fn setting_icon(p: &Painter, center: Pos2, tab: usize, color: Color32) {
    let s = Stroke::new(1.45, color);
    let at = |x, y| center + vec2(x, y);
    match tab {
        0 => {
            for (y, dot_x) in [(-3.5, -2.5), (3.5, 2.5)] {
                p.line_segment([at(-6.5, y), at(6.5, y)], s);
                p.circle_filled(at(dot_x, y), 2.2, color);
            }
        }
        1 => {
            p.rect_stroke(
                Rect::from_center_size(at(-2.5, 0.), vec2(7., 4.5)),
                2.2,
                s,
                StrokeKind::Middle,
            );
            p.rect_stroke(
                Rect::from_center_size(at(2.5, 0.), vec2(7., 4.5)),
                2.2,
                s,
                StrokeKind::Middle,
            );
        }
        2 => {
            p.rect_stroke(
                Rect::from_center_size(center, vec2(13., 10.)),
                2,
                s,
                StrokeKind::Middle,
            );
            p.line_segment([at(-6., 2.), at(6., 2.)], s);
        }
        3 => {
            p.rect_stroke(
                Rect::from_center_size(center, vec2(13., 8.5)),
                3,
                s,
                StrokeKind::Middle,
            );
            p.line_segment([at(-3.5, -1.2), at(3.5, -1.2)], s);
            p.line_segment([at(-3.5, 1.5), at(1.5, 1.5)], s);
        }
        4 => {
            p.add(Shape::line(
                vec![
                    at(-5.5, 3.5),
                    at(-4., -2.),
                    at(0., -5.5),
                    at(4., -2.),
                    at(5.5, 3.5),
                    at(-5.5, 3.5),
                ],
                s,
            ));
            p.circle_filled(at(0., 5.5), 1.5, color);
        }
        5 => {
            p.add(Shape::ellipse_stroke(at(0., -3.8), vec2(5.5, 2.2), s));
            p.line_segment([at(-5.5, -3.8), at(-5.5, 3.8)], s);
            p.line_segment([at(5.5, -3.8), at(5.5, 3.8)], s);
            p.add(Shape::ellipse_stroke(at(0., 3.8), vec2(5.5, 2.2), s));
        }
        _ => {
            p.circle_stroke(center, 6.5, s);
            p.circle_filled(at(0., -2.6), 1.1, color);
            p.line_segment([at(0., -0.4), at(0., 3.6)], Stroke::new(1.6, color));
        }
    }
}

/// Distinct squircle badges for apps, circular monogram badges for domains (globe for raw IPs).
pub fn badge(ui: &Ui, center: Pos2, name: &str, site: bool) {
    let p = ui.painter();
    let clean = if site {
        name.strip_prefix("www.").unwrap_or(name)
    } else {
        display_app_name(name)
    };
    let h = clean
        .bytes()
        .fold(2166136261u32, |n, b| n.wrapping_mul(16777619) ^ b as u32);
    let (light, dark) = [
        (BLUE, rgb(129, 166, 255)),
        (rgb(0, 140, 110), rgb(52, 216, 173)),
        (rgb(115, 79, 210), rgb(181, 153, 255)),
        (rgb(206, 84, 34), rgb(255, 162, 102)),
        (rgb(14, 126, 196), rgb(104, 198, 255)),
        (rgb(204, 48, 86), rgb(255, 122, 150)),
        (rgb(176, 116, 10), rgb(245, 196, 82)),
        (rgb(14, 148, 156), rgb(78, 216, 224)),
    ][h as usize % 8];
    let color = if ui.visuals().dark_mode { dark } else { light };
    let fill = color.gamma_multiply(if ui.visuals().dark_mode { 0.18 } else { 0.12 });
    let ch = clean.chars().next().unwrap_or('?').to_ascii_uppercase();
    if site {
        p.circle_filled(center, 13., fill);
        if clean.parse::<std::net::IpAddr>().is_ok() {
            globe(p, center, 7.6, Stroke::new(1.35, color));
        } else {
            p.text(
                center,
                Align2::CENTER_CENTER,
                ch,
                font_semibold(13.5),
                color,
            );
        }
        return;
    }
    p.rect_filled(Rect::from_center_size(center, Vec2::splat(26.)), 8, fill);
    p.text(
        center,
        Align2::CENTER_CENTER,
        ch,
        font_semibold(13.5),
        color,
    );
}
