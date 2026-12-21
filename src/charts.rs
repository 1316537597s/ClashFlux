use crate::{model::*, store::Ranking};
use chrono::{Local, TimeZone};
use eframe::egui::*;

pub const BLUE: Color32 = Color32::from_rgb(66, 103, 252);
pub const GREEN: Color32 = Color32::from_rgb(14, 188, 147);
pub const WARN: Color32 = Color32::from_rgb(219, 126, 34);
#[derive(Clone, Copy)]
pub struct Palette {
    pub bg: Color32,
    pub panel: Color32,
    pub rail: Color32,
    pub text: Color32,
    pub sub: Color32,
    pub edge: Color32,
    pub selected: Color32,
    pub blue: Color32,
    pub green: Color32,
}
pub const fn rgb(r: u8, g: u8, b: u8) -> Color32 {
    Color32::from_rgb(r, g, b)
}
impl Palette {
    pub fn new(dark: bool) -> Self {
        if dark {
            Self {
                bg: rgb(22, 26, 34),
                panel: rgb(29, 34, 46),
                rail: rgb(27, 34, 53),
                text: rgb(239, 243, 255),
                sub: rgb(171, 183, 210),
                edge: rgb(53, 62, 82),
                selected: rgb(43, 62, 112),
                blue: rgb(108, 156, 255),
                green: rgb(40, 220, 177),
            }
        } else {
            Self {
                bg: Color32::WHITE,
                panel: Color32::WHITE,
                rail: rgb(240, 243, 255),
                text: rgb(19, 27, 52),
                sub: rgb(91, 104, 135),
                edge: rgb(222, 228, 241),
                selected: rgb(219, 228, 255),
                blue: BLUE,
                green: rgb(0, 162, 126),
            }
        }
    }
}
pub fn fonts(ctx: &Context) {
    let mut defs = FontDefinitions::default();
    let root = std::env::var("WINDIR").unwrap_or_else(|_| "C:\\Windows".into());
    let mut load = |label: &str, file: &str| {
        let path = if file.starts_with('/') {
            file.into()
        } else {
            format!("{root}/Fonts/{file}")
        };
        if let Ok(bytes) = std::fs::read(path) {
            defs.font_data
                .insert(label.into(), FontData::from_owned(bytes).into());
            true
        } else {
            false
        }
    };
    let regular = load("cn", "msyh.ttc")
        || load(
            "cn",
            "/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc",
        )
        || load("cn", "/usr/share/fonts/truetype/wqy/wqy-microhei.ttc");
    let bold = load("bold", "msyhbd.ttc");
    let icons = load("mdl", "segmdl2.ttf");
    if regular {
        for fam in [FontFamily::Proportional, FontFamily::Monospace] {
            defs.families.get_mut(&fam).unwrap().push("cn".into());
        }
    }
    for (family, has) in [("bold", bold), ("mdl", icons)] {
        let mut v = defs.families[&FontFamily::Proportional].clone();
        if has {
            v.insert(0, family.to_owned());
        }
        defs.families.insert(FontFamily::Name(family.into()), v);
    }
    ctx.set_fonts(defs);
    for theme in [Theme::Dark, Theme::Light] {
        let p = Palette::new(theme == Theme::Dark);
        ctx.style_mut_of(theme, |s| {
            s.visuals.override_text_color = Some(p.text);
            s.visuals.selection.bg_fill = p.selected;
            s.visuals.selection.stroke = Stroke::new(1., p.blue);
            s.visuals.panel_fill = p.bg;
            s.visuals.widgets.inactive.bg_fill = p.rail;
            s.visuals.widgets.inactive.weak_bg_fill = p.rail;
            s.visuals.widgets.hovered.weak_bg_fill = p.selected;
            s.spacing.item_spacing = vec2(9., 8.);
            s.spacing.button_padding = vec2(10., 6.);
            s.spacing.interact_size.y = 28.;
            for ty in [TextStyle::Button, TextStyle::Body] {
                s.text_styles.insert(ty, FontId::proportional(14.));
            }
        })
    }
}
pub fn font(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("bold".into()))
}
pub fn rich(s: impl Into<String>, n: f32) -> RichText {
    RichText::new(s).font(font(n))
}
pub fn left(p: &Painter, at: Pos2, s: impl ToString, font: FontId, c: Color32) -> Rect {
    p.text(at, Align2::LEFT_CENTER, s, font, c)
}
pub fn right(p: &Painter, at: Pos2, s: impl ToString, n: f32, c: Color32) {
    p.text(at, Align2::RIGHT_CENTER, s, FontId::proportional(n), c);
}
pub fn box_frame(p: Palette) -> Frame {
    Frame::new()
        .fill(p.panel)
        .corner_radius(12)
        .stroke(Stroke::new(1., p.edge))
        .inner_margin(16)
}
pub fn format_time(t: i64, fmt: &str) -> String {
    if t <= 0 {
        return "—".into();
    }
    Local
        .timestamp_opt(t, 0)
        .single()
        .map(|d| d.format(fmt).to_string())
        .unwrap_or("—".into())
}
pub fn segment(ui: &mut Ui, p: Palette, selected: &mut usize, labels: &[&str], width: f32) {
    let (r, _) = ui.allocate_exact_size(vec2(width * labels.len() as f32, 33.), Sense::hover());
    ui.painter()
        .rect(r, 8, p.rail, Stroke::new(1., p.edge), StrokeKind::Inside);
    let id = ui.next_auto_id();
    for (i, label) in labels.iter().enumerate() {
        let a = Rect::from_min_size(r.min + vec2(i as f32 * width, 0.), vec2(width, r.height()))
            .shrink(2.);
        let resp = ui
            .interact(a, id.with(i), Sense::click())
            .on_hover_cursor(CursorIcon::PointingHand);
        if resp.clicked() {
            *selected = i
        }
        if *selected == i || resp.hovered() {
            ui.painter()
                .rect_filled(a, 7, if *selected == i { BLUE } else { p.selected });
        }
        ui.painter().text(
            a.center(),
            Align2::CENTER_CENTER,
            *label,
            FontId::proportional(14.),
            if *selected == i {
                Color32::WHITE
            } else {
                p.text
            },
        );
    }
}
pub fn metric(ui: &Ui, at: Pos2, f: Option<Flow>, size: f32, p: Palette) {
    let s = f.map(|f| bytes(f.total())).unwrap_or_else(|| "—".into());
    let (num, unit) = s.split_once(' ').unwrap_or((&s, ""));
    let r = left(ui.painter(), at, num, font(size), p.text);
    left(
        ui.painter(),
        pos2(r.right() + 5., r.center().y + 2.),
        unit,
        FontId::proportional(size * 0.64),
        p.sub,
    );
}
pub fn progress(painter: &Painter, r: Rect, ratio: f32, p: Palette) {
    painter.rect_filled(r, 5, p.edge);
    if ratio > 0. {
        painter.rect_filled(
            Rect::from_min_size(r.min, vec2(r.width() * ratio.min(1.), r.height())),
            5,
            p.blue,
        );
    }
}
pub fn curve(ui: &mut Ui, p: Palette, series: &[(i64, Flow)], minutes: i64, end: i64, h: f32) {
    let (area, response) = ui.allocate_exact_size(vec2(ui.available_width(), h), Sense::hover());
    let r = Rect::from_min_max(area.min + vec2(86., 6.), area.max - vec2(21., 24.));
    let peak = series
        .iter()
        .map(|v| v.1.down.max(v.1.up))
        .max()
        .unwrap_or(0)
        .max(1024);
    let base = 10f64.powi((peak as f64).log10().floor() as i32);
    let max = ((peak as f64 / base * 1.08).ceil() * base) as u64;
    let painter = ui.painter();
    let (unit, scale) = if max >= 1048576 {
        ("MB/s", 1048576.)
    } else {
        ("KB/s", 1024.)
    };
    for i in 0..=4 {
        let y = r.bottom() - i as f32 * r.height() / 4.;
        let text = format!("{:.1} {unit}", max as f64 / scale * i as f64 / 4.);
        right(painter, pos2(r.left() - 8., y), text, 11.5, p.sub);
        painter.hline(r.x_range(), y, Stroke::new(1., p.edge));
    }
    let start = end - minutes * 60;
    let x = |t| r.left() + (t - start) as f32 / (end - start) as f32 * r.width();
    for i in 0..=5 {
        let t = start + i * (end - start) / 5;
        painter.text(
            pos2(x(t), r.bottom() + 14.),
            Align2::CENTER_CENTER,
            format_time(t, "%H:%M"),
            FontId::proportional(12.),
            p.sub,
        );
    }
    if series.is_empty() {
        painter.text(
            r.center(),
            Align2::CENTER_CENTER,
            "暂无采样",
            FontId::proportional(15.),
            p.sub,
        );
        return;
    }
    for (down, color) in [(true, p.blue), (false, p.green)] {
        let mut mesh = Mesh::default();
        let mut last = None;
        let mut lines = Vec::new();
        for &(t, f) in series {
            let val = if down { f.down } else { f.up };
            let pt = pos2(
                x(t).clamp(r.left(), r.right()),
                r.bottom() - r.height() * val as f32 / max as f32,
            );
            let k = mesh.vertices.len() as u32;
            mesh.colored_vertex(pt, color.gamma_multiply(0.30));
            mesh.colored_vertex(pos2(pt.x, r.bottom()), color.gamma_multiply(0.015));
            if let Some((prev, other)) = last
                && t - prev <= 65
            {
                mesh.add_triangle(k - 2, k - 1, k);
                mesh.add_triangle(k - 1, k + 1, k);
                lines.push(Shape::line_segment([other, pt], Stroke::new(1.9, color)));
            }
            last = Some((t, pt));
        }
        painter.add(Shape::mesh(mesh));
        painter.extend(lines);
        if let Some((_, pt)) = last {
            painter.circle_filled(pt, 3.8, color);
        }
    }
    if let Some(pos) = response.hover_pos()
        && r.contains(pos)
        && let Some(&(t, f)) = series.iter().min_by_key(|v| (x(v.0) - pos.x).abs() as i32)
    {
        painter.vline(x(t), r.y_range(), Stroke::new(1., p.sub));
        response.on_hover_text(format!(
            "{}\n↓  {}\n↑  {}",
            format_time(t, "%H:%M:%S"),
            speed(f.down),
            speed(f.up)
        ));
    }
}
pub fn history_bars(ui: &mut Ui, p: Palette, rows: &Ranking) {
    if rows.is_empty() {
        return;
    }
    let peak = rows.iter().map(|x| x.1.total()).max().unwrap_or(0).max(1);
    let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 126.), Sense::hover());
    let step = r.width() / rows.len() as f32;
    let width = (step * 0.67).clamp(1., 55.);
    for (i, (d, f)) in rows.iter().rev().enumerate() {
        let cx = r.left() + (i as f32 + 0.5) * step;
        let y = r.bottom() - 25.;
        let unit = (r.height() - 30.) / peak as f32;
        let mid = y - f.down as f32 * unit;
        for (bot, h, c) in [(y, f.down, p.blue), (mid, f.up, p.green)] {
            if h > 0 {
                ui.painter().rect_filled(
                    Rect::from_min_size(
                        pos2(cx - width / 2., bot - h as f32 * unit),
                        vec2(width, h as f32 * unit),
                    ),
                    2,
                    c,
                );
            }
        }
        if i % (85. / step).ceil().max(1.) as usize == 0 {
            ui.painter().text(
                pos2(cx, y + 13.),
                Align2::CENTER_CENTER,
                d,
                FontId::proportional(11.),
                p.sub,
            );
        }
    }
    if let Some(pos) = resp.hover_pos()
        && let Some((d, f)) = rows.iter().rev().nth(((pos.x - r.left()) / step) as usize)
    {
        resp.on_hover_text(format!("{d}  ↓ {}   ↑ {}", bytes(f.down), bytes(f.up)));
    }
}
pub fn merge_domains(rows: Ranking) -> Ranking {
    let mut map = std::collections::HashMap::new();
    for (host, f) in rows {
        *map.entry(root_domain(&host).to_owned())
            .or_insert(Flow::default()) += f
    }
    let mut list: Ranking = map.into_iter().collect();
    list.sort_by(|a, b| b.1.total().cmp(&a.1.total()).then_with(|| a.0.cmp(&b.0)));
    list
}
pub fn badge(p: &Painter, center: Pos2, name: &str) {
    let h = name
        .bytes()
        .fold(0u32, |n, b| n.wrapping_mul(31) + b as u32);
    let color = [
        BLUE,
        GREEN,
        rgb(123, 97, 212),
        rgb(226, 127, 69),
        rgb(65, 142, 207),
        rgb(204, 88, 113),
    ][h as usize % 6];
    p.rect_filled(Rect::from_center_size(center, Vec2::splat(23.)), 7, color);
    p.text(
        center,
        Align2::CENTER_CENTER,
        name.chars().next().unwrap_or('?').to_ascii_uppercase(),
        font(13.),
        Color32::WHITE,
    );
}
