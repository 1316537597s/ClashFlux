use crate::{model::*, store::Ranking};
use chrono::{Local, TimeZone};
use eframe::egui::*;

pub const BLUE: Color32 = Color32::from_rgb(51, 92, 238);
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
                bg: rgb(21, 26, 37),
                panel: rgb(30, 37, 51),
                rail: rgb(31, 40, 63),
                text: rgb(242, 246, 255),
                sub: rgb(169, 184, 210),
                edge: rgb(55, 66, 87),
                selected: rgb(42, 62, 109),
                blue: rgb(112, 161, 255),
                green: rgb(62, 218, 181),
            }
        } else {
            Self {
                bg: rgb(248, 250, 254),
                panel: Color32::WHITE,
                rail: rgb(237, 242, 255),
                text: rgb(21, 30, 53),
                sub: rgb(90, 105, 133),
                edge: rgb(219, 227, 240),
                selected: rgb(216, 227, 255),
                blue: BLUE,
                green: rgb(0, 154, 122),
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
        if let Some(blob) = crate::platform::font_blob(&path) {
            defs.font_data
                .insert(label.into(), FontData::from_blob(blob, 0).into());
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
    if regular {
        for fam in [FontFamily::Proportional, FontFamily::Monospace] {
            defs.families.get_mut(&fam).unwrap().push("cn".into());
        }
    }
    let mut v = defs.families[&FontFamily::Proportional].clone();
    if bold {
        v.insert(0, "bold".into());
    }
    defs.families.insert(FontFamily::Name("bold".into()), v);
    ctx.set_fonts(defs);
    for theme in [Theme::Dark, Theme::Light] {
        let p = Palette::new(theme == Theme::Dark);
        ctx.style_mut_of(theme, |s| {
            s.visuals.override_text_color = Some(p.text);
            s.visuals.selection.bg_fill = p.selected;
            s.visuals.selection.stroke = Stroke::new(1., p.blue);
            s.visuals.panel_fill = p.bg;
            s.visuals.window_fill = p.panel;
            s.visuals.window_stroke = Stroke::new(1., p.edge);
            s.visuals.extreme_bg_color = p.bg;
            s.visuals.weak_text_color = Some(p.sub);
            s.visuals.hyperlink_color = p.blue;
            let w = &mut s.visuals.widgets;
            w.noninteractive.bg_stroke = Stroke::new(1., p.edge);
            for (state, fill, border) in [
                (&mut w.inactive, p.bg, p.edge),
                (&mut w.hovered, p.selected, p.blue),
                (&mut w.active, p.selected, p.blue),
                (&mut w.open, p.selected, p.blue),
            ] {
                state.bg_stroke = Stroke::new(1., border);
                state.fg_stroke = Stroke::new(1.7, p.blue);
                state.bg_fill = fill;
                state.weak_bg_fill = fill;
                state.corner_radius = 7.into();
                state.expansion = 0.;
            }
            s.spacing.item_spacing = vec2(10., 10.);
            s.spacing.button_padding = vec2(12., 6.);
            s.spacing.interact_size.y = 32.;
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
pub fn ellipsis(p: &Painter, r: Rect, s: &str, id: FontId, color: Color32) {
    let mut job = text::LayoutJob::simple_singleline(s.to_owned(), id, color);
    job.wrap = text::TextWrapping::truncate_at_width(r.width().max(1.));
    let galley = p.layout_job(job);
    p.galley(
        r.left_center() - vec2(0., galley.size().y / 2.),
        galley,
        color,
    );
}
pub fn empty_state(ui: &mut Ui, p: Palette, message: &str) {
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 110.), Sense::hover());
    ui.painter().text(
        r.center(),
        Align2::CENTER_CENTER,
        message,
        FontId::proportional(14.),
        p.sub,
    );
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
    let (r, container) =
        ui.allocate_exact_size(vec2(width * labels.len() as f32, 36.), Sense::hover());
    ui.painter()
        .rect(r, 9, p.panel, Stroke::new(1., p.edge), StrokeKind::Inside);
    for (i, label) in labels.iter().enumerate() {
        let slot = Rect::from_min_size(r.min + vec2(i as f32 * width, 0.), vec2(width, r.height()));
        let a = slot.shrink(2.);
        let resp = ui
            .interact(slot, container.id.with(i), Sense::click())
            .on_hover_cursor(CursorIcon::PointingHand);
        if resp.clicked() && *selected != i {
            *selected = i;
            ui.ctx().request_repaint();
        }
        if *selected == i || resp.hovered() || resp.has_focus() {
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
pub fn metric(ui: &Ui, at: Pos2, s: &str, size: f32, p: Palette) {
    let (num, unit) = s.split_once(' ').unwrap_or((s, ""));
    let r = left(ui.painter(), at, num, font(size), p.text);
    left(
        ui.painter(),
        pos2(r.right() + 5., r.center().y + 2.),
        unit,
        FontId::proportional(size * 0.60),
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
fn speed_scale(peak: u64) -> (&'static str, f64, f64) {
    let mut scale = 1.;
    let mut unit = "B/s";
    for next in ["KB/s", "MB/s", "GB/s", "TB/s", "PB/s"] {
        if (peak as f64) < scale * 1024. {
            break;
        }
        scale *= 1024.;
        unit = next;
    }
    // 先换算显示单位，再为四条等距刻度选择便于阅读的间隔。
    let step = peak as f64 * 1.05 / scale / 4.;
    let base = 10f64.powf(step.log10().floor());
    let step = [1., 1.5, 2., 2.5, 3., 4., 5., 6., 8., 10.]
        .into_iter()
        .map(|v| v * base)
        .find(|v| *v >= step)
        .unwrap_or(10. * base);
    (unit, step, step * scale * 4.)
}
pub fn curve(
    ui: &mut Ui,
    p: Palette,
    series: &[(i64, Flow)],
    live_since: Option<i64>,
    minutes: i64,
    end: i64,
    h: f32,
) {
    let (area, response) = ui.allocate_exact_size(vec2(ui.available_width(), h), Sense::hover());
    if !ui.is_rect_visible(area) {
        return;
    }
    let start = end - minutes * 60;
    let series =
        &series[series.partition_point(|v| v.0 < start)..series.partition_point(|v| v.0 <= end)];
    let peak = series
        .iter()
        .map(|v| v.1.down.max(v.1.up))
        .max()
        .unwrap_or(0);
    let (unit, step, max) = speed_scale(if peak == 0 { 1024 } else { peak });
    let r = Rect::from_min_max(area.min + vec2(74., 10.), area.max - vec2(19., 26.));
    let painter = ui.painter();
    let x = |t| r.left() + (t - start) as f32 / (end - start) as f32 * r.width();
    let y = |v: u64| r.bottom() - r.height() * (v as f64 / max) as f32;
    for i in 0..=4 {
        let y = r.bottom() - i as f32 * r.height() / 4.;
        let tick = format!("{:.2}", step * i as f64);
        let label = tick.trim_end_matches('0').trim_end_matches('.');
        right(
            painter,
            pos2(r.left() - 10., y),
            format!("{label} {unit}"),
            13.,
            p.sub,
        );
        painter.hline(r.x_range(), y, Stroke::new(1., p.edge));
    }
    let divisions = if r.width() >= 780. {
        15
    } else if minutes % 10 == 0 {
        10
    } else {
        5
    };
    for i in 0..=divisions {
        let t = start + i * (end - start) / divisions;
        painter.text(
            pos2(x(t), r.bottom() + 17.),
            Align2::CENTER_CENTER,
            format_time(t, "%H:%M"),
            FontId::proportional(13.),
            p.sub,
        );
    }
    if series.is_empty() {
        let caption = "等待网速采样";
        let tag = Rect::from_center_size(r.center(), vec2(122., 32.));
        painter.rect_filled(tag, 8, p.bg);
        painter.text(
            tag.center(),
            Align2::CENTER_CENTER,
            caption,
            FontId::proportional(14.),
            p.sub,
        );
        return;
    }
    // 存档按分钟采样，实时部分按秒采样。分别断开缺少采样的区间。
    let live = |t| live_since.is_some_and(|since| t >= since);
    for (down, color) in [(true, p.blue), (false, p.green)] {
        let mut mesh = Mesh::default();
        mesh.reserve_vertices(series.len() * 2);
        mesh.reserve_triangles(series.len() * 2);
        let mut lines = Vec::new();
        let point = |t, f: Flow| pos2(x(t), y(if down { f.down } else { f.up }));
        for run in series.chunk_by(|a, b| b.0 - a.0 <= if live(a.0) { 3 } else { 60 }) {
            let mut line = Vec::with_capacity(run.len());
            for &(t, f) in run {
                let pt = point(t, f);
                let k = mesh.vertices.len() as u32;
                mesh.colored_vertex(pt, color.gamma_multiply(0.33));
                mesh.colored_vertex(pos2(pt.x, r.bottom()), color.gamma_multiply(0.02));
                if !line.is_empty() {
                    mesh.add_triangle(k - 2, k - 1, k);
                    mesh.add_triangle(k - 1, k + 1, k);
                }
                line.push(pt);
            }
            if line.len() > 1 {
                lines.push(Shape::line(line, Stroke::new(2., color)));
            } else {
                lines.push(Shape::circle_filled(line[0], 2., color));
            }
        }
        painter.add(Shape::mesh(mesh));
        painter.extend(lines);
        if let Some(&(t, f)) = series.last() {
            painter.circle(point(t, f), 4.3, color, Stroke::new(1.3, p.panel));
        }
    }
    if let Some(pos) = response.hover_pos()
        && r.contains(pos)
    {
        let k = series.partition_point(|v| x(v.0) < pos.x);
        let near = &series[k.saturating_sub(1)..(k + 1).min(series.len())];
        if let Some(&(t, f)) = near
            .iter()
            .min_by(|a, b| (x(a.0) - pos.x).abs().total_cmp(&(x(b.0) - pos.x).abs()))
            && (x(t) - pos.x).abs()
                <= if live(t) {
                    8.
                } else {
                    (x(start + 30) - x(start)).max(8.)
                }
        {
            painter.vline(x(t), r.y_range(), Stroke::new(1., p.sub));
            for (v, c) in [(f.down, p.blue), (f.up, p.green)] {
                painter.circle(pos2(x(t), y(v)), 4., p.panel, Stroke::new(2., c));
            }
            response.on_hover_ui_at_pointer(|ui| {
                ui.label(rich(format_time(t, "%H:%M:%S"), 14.));
                ui.colored_label(p.blue, format!("下载    {}", speed(f.down)));
                ui.colored_label(p.green, format!("上传    {}", speed(f.up)));
            });
        }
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
    let y = r.bottom() - 25.;
    ui.painter().hline(r.x_range(), y, Stroke::new(1., p.edge));
    let mut label_end = r.left();
    for (i, (d, f)) in rows.iter().rev().enumerate() {
        let cx = r.left() + (i as f32 + 0.5) * step;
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
        let label_x = cx.clamp(r.left() + 37., r.right() - 37.);
        if label_x - 37. >= label_end {
            ui.painter().text(
                pos2(label_x, y + 15.),
                Align2::CENTER_CENTER,
                d,
                FontId::proportional(12.),
                p.sub,
            );
            label_end = label_x + 43.;
        }
    }
    if let Some(pos) = resp.hover_pos()
        && let Some((d, f)) = rows.iter().rev().nth(((pos.x - r.left()) / step) as usize)
    {
        resp.on_hover_ui_at_pointer(|ui| {
            ui.label(rich(d, 14.));
            ui.colored_label(p.blue, format!("下载    {}", bytes(f.down)));
            ui.colored_label(p.green, format!("上传    {}", bytes(f.up)));
        });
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
fn globe(p: &Painter, center: Pos2, radius: f32, stroke: Stroke) {
    p.circle_stroke(center, radius, stroke);
    p.add(Shape::ellipse_stroke(
        center,
        vec2(radius * 0.44, radius),
        stroke,
    ));
    p.hline(center.x - radius..=center.x + radius, center.y, stroke);
}

pub fn nav_icon(p: &Painter, center: Pos2, page: usize, color: Color32) {
    let s = Stroke::new(1.65, color);
    let at = |x, y| center + vec2(x, y);
    match page {
        0 => {
            for (x, y) in [(-6., 1.), (0., -9.), (6., -4.)] {
                p.line_segment([at(x, y), at(x, 8.)], Stroke::new(2.8, color));
            }
        }
        1 => {
            p.add(Shape::line(
                vec![
                    at(-10., 0.),
                    at(-5., 0.),
                    at(-2., -8.),
                    at(2., 8.),
                    at(5., 0.),
                    at(10., 0.),
                ],
                s,
            ));
        }
        2 => {
            for x in [-5., 5.] {
                for y in [-5., 5.] {
                    p.rect_stroke(
                        Rect::from_center_size(at(x, y), Vec2::splat(7.)),
                        2,
                        s,
                        StrokeKind::Middle,
                    );
                }
            }
        }
        3 => globe(p, center, 9., s),
        4 => {
            p.circle_stroke(at(0., -6.), 3., s);
            for side in [-1., 1.] {
                p.line_segment([at(side * 1.5, -3.5), at(side * 5.5, 3.5)], s);
                p.circle_stroke(at(side * 7., 6.), 3., s);
            }
        }
        5 => {
            p.circle_stroke(center, 9., s);
            p.add(Shape::line(vec![at(0., -5.), center, at(4., 2.)], s));
        }
        6 => {
            p.add(Shape::closed_line(
                vec![
                    at(-7., -8.),
                    at(7., -8.),
                    at(7., 9.),
                    at(0., 5.),
                    at(-7., 9.),
                ],
                s,
            ));
        }
        _ => {
            p.circle_stroke(center, 6.9, s);
            p.circle_stroke(center, 2.7, s);
            for i in 0..8 {
                let v = Vec2::angled(std::f32::consts::FRAC_PI_4 * i as f32);
                p.line_segment([center + v * 7., center + v * 9.6], Stroke::new(2.4, color));
            }
        }
    }
}

pub fn badge(ui: &Ui, center: Pos2, name: &str, site: bool) {
    let p = ui.painter();
    let h = name
        .bytes()
        .fold(0u32, |n, b| n.wrapping_mul(31) + b as u32);
    let (light, dark) = [
        (BLUE, rgb(129, 166, 255)),
        (rgb(0, 135, 107), rgb(52, 216, 173)),
        (rgb(115, 79, 210), rgb(181, 153, 255)),
        (rgb(196, 87, 31), rgb(255, 168, 104)),
        (rgb(15, 119, 188), rgb(111, 200, 255)),
        (rgb(195, 56, 91), rgb(255, 129, 154)),
    ][h as usize % 6];
    let color = if ui.visuals().dark_mode { dark } else { light };
    let fill = color.gamma_multiply(0.15);
    if site {
        p.circle_filled(center, 13., fill);
        globe(p, center, 8., Stroke::new(1.4, color));
        return;
    }
    p.rect_filled(Rect::from_center_size(center, Vec2::splat(26.)), 7, fill);
    p.text(
        center,
        Align2::CENTER_CENTER,
        name.chars().next().unwrap_or('?').to_ascii_uppercase(),
        font(15.),
        color,
    );
}
