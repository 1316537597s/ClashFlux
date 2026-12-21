use crate::{model::*, store::Ranking, ui::*};
use chrono::{Local, TimeZone};
use eframe::egui::*;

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
    let step = peak as f64 * 1.08 / scale / 4.;
    let base = 10f64.powf(step.log10().floor());
    let step = [1., 1.5, 2., 2.5, 3., 4., 5., 6., 8., 10.]
        .into_iter()
        .map(|v| v * base)
        .find(|v| *v >= step)
        .unwrap_or(10. * base);
    (unit, step, step * scale * 4.)
}

fn byte_scale(peak: u64) -> (&'static str, f64, f64) {
    let mut scale = 1.;
    let mut unit = "B";
    for next in ["KB", "MB", "GB", "TB", "PB"] {
        if (peak as f64) < scale * 1024. {
            break;
        }
        scale *= 1024.;
        unit = next;
    }
    let step = peak as f64 * 1.12 / scale / 3.;
    let base = 10f64.powf(step.log10().floor());
    let step = [1., 1.5, 2., 2.5, 3., 4., 5., 6., 8., 10.]
        .into_iter()
        .map(|v| v * base)
        .find(|v| *v >= step)
        .unwrap_or(10. * base);
    (unit, step, step * scale * 3.)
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
    let r = Rect::from_min_max(area.min + vec2(68., 12.), area.max - vec2(16., 26.));
    let painter = ui.painter();
    let x = |t| r.left() + (t - start) as f32 / (end - start) as f32 * r.width();
    let y = |v: u64| r.bottom() - r.height() * (v as f64 / max) as f32;

    for i in 0..=4 {
        let gy = r.bottom() - i as f32 * r.height() / 4.;
        let tick = format!("{:.2}", step * i as f64);
        let label = tick.trim_end_matches('0').trim_end_matches('.');
        right(
            painter,
            pos2(r.left() - 10., gy),
            format!("{label} {unit}"),
            12.,
            p.muted,
        );
        let grid_color = if i == 0 {
            p.edge
        } else {
            p.edge_subtle
                .gamma_multiply(if p.dark { 0.9 } else { 0.85 })
        };
        painter.hline(r.x_range(), gy, Stroke::new(1., grid_color));
    }

    let divisions = if r.width() >= 760. {
        15
    } else if minutes % 10 == 0 {
        10
    } else {
        5
    };
    for i in 0..=divisions {
        let t = start + i * (end - start) / divisions;
        painter.text(
            pos2(x(t), r.bottom() + 16.),
            Align2::CENTER_CENTER,
            format_time(t, "%H:%M"),
            font_regular(12.),
            p.muted,
        );
    }

    if series.is_empty() {
        let tag = Rect::from_center_size(r.center(), vec2(136., 32.));
        painter.rect(
            tag,
            9,
            p.surface_alt,
            Stroke::new(1., p.edge_subtle),
            StrokeKind::Inside,
        );
        painter.text(
            tag.center(),
            Align2::CENTER_CENTER,
            "等待网速采样",
            font_medium(13.),
            p.sub,
        );
        return;
    }

    // Archived points are minute-level; live points are second-level. Break gaps cleanly.
    let live = |t| live_since.is_some_and(|since| t >= since);
    for (down, color) in [(true, p.blue), (false, p.green)] {
        let mut mesh = Mesh::default();
        mesh.reserve_vertices(series.len() * 2);
        mesh.reserve_triangles(series.len() * 2);
        let mut lines = Vec::new();
        let point = |t, f: Flow| pos2(x(t), y(if down { f.down } else { f.up }));
        let top_alpha = if down {
            if p.dark { 0.28 } else { 0.22 }
        } else if p.dark {
            0.22
        } else {
            0.16
        };
        for run in series.chunk_by(|a, b| b.0 - a.0 <= if live(a.0) { 3 } else { 60 }) {
            let mut line = Vec::with_capacity(run.len());
            for &(t, f) in run {
                let pt = point(t, f);
                let k = mesh.vertices.len() as u32;
                mesh.colored_vertex(pt, color.gamma_multiply(top_alpha));
                mesh.colored_vertex(pos2(pt.x, r.bottom()), color.gamma_multiply(0.01));
                if !line.is_empty() {
                    mesh.add_triangle(k - 2, k - 1, k);
                    mesh.add_triangle(k - 1, k + 1, k);
                }
                line.push(pt);
            }
            if line.len() > 1 {
                lines.push(Shape::line(line, Stroke::new(2., color)));
            } else {
                lines.push(Shape::circle_filled(line[0], 2.2, color));
            }
        }
        painter.add(Shape::mesh(mesh));
        painter.extend(lines);
        if let Some(&(t, f)) = series.last() {
            let tip = point(t, f);
            painter.circle_filled(tip, 7.5, color.gamma_multiply(0.20));
            painter.circle(tip, 4.2, color, Stroke::new(1.6, p.panel));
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
            painter.vline(
                x(t),
                r.y_range(),
                Stroke::new(1., p.sub.gamma_multiply(0.6)),
            );
            for (v, c) in [(f.down, p.blue), (f.up, p.green)] {
                painter.circle(pos2(x(t), y(v)), 4.5, p.panel, Stroke::new(2.2, c));
            }
            response.on_hover_ui_at_pointer(|ui| {
                ui.spacing_mut().item_spacing.y = 4.;
                ui.label(
                    RichText::new(format_time(t, "%H:%M:%S"))
                        .font(font_semibold(13.))
                        .color(p.text),
                );
                for (label, val, c) in [("下载", f.down, p.blue), ("上传", f.up, p.green)] {
                    ui.horizontal(|ui| {
                        let (dot, _) = ui.allocate_exact_size(vec2(7., 7.), Sense::hover());
                        ui.painter().circle_filled(dot.center(), 3., c);
                        ui.label(RichText::new(label).font(font_regular(12.5)).color(p.sub));
                        ui.label(
                            RichText::new(speed(val))
                                .font(font_medium(12.5))
                                .color(p.text),
                        );
                    });
                }
            });
        }
    }
}

pub fn history_bars(ui: &mut Ui, p: Palette, rows: &Ranking) {
    if rows.is_empty() {
        return;
    }
    // Header legend row
    ui.horizontal(|ui| {
        ui.label(
            RichText::new("流量趋势")
                .font(font_semibold(14.))
                .color(p.text),
        );
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            for (label, c) in [("上传", p.green), ("下载", p.blue)] {
                ui.label(RichText::new(label).font(font_regular(12.)).color(p.sub));
                let (dot, _) = ui.allocate_exact_size(vec2(8., 8.), Sense::hover());
                ui.painter().rect_filled(dot, 2.5, c);
                ui.add_space(6.);
            }
        });
    });
    ui.add_space(4.);

    let peak = rows.iter().map(|x| x.1.total()).max().unwrap_or(0).max(1);
    let (unit, step, max) = byte_scale(peak);
    let (area, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 144.), Sense::hover());
    if !ui.is_rect_visible(area) {
        return;
    }
    let r = Rect::from_min_max(area.min + vec2(62., 8.), area.max - vec2(10., 24.));
    let painter = ui.painter();

    for i in 0..=3 {
        let gy = r.bottom() - i as f32 * r.height() / 3.;
        let tick = format!("{:.2}", step * i as f64);
        let label = tick.trim_end_matches('0').trim_end_matches('.');
        right(
            painter,
            pos2(r.left() - 10., gy),
            format!("{label} {unit}"),
            11.5,
            p.muted,
        );
        painter.hline(
            r.x_range(),
            gy,
            Stroke::new(1., if i == 0 { p.edge } else { p.edge_subtle }),
        );
    }

    let step_x = r.width() / rows.len() as f32;
    let width = (step_x * 0.56).clamp(3., 44.);
    let hovered_idx = resp
        .hover_pos()
        .filter(|pos| r.contains(*pos))
        .map(|pos| (((pos.x - r.left()) / step_x) as usize).min(rows.len() - 1));

    let mut label_end = r.left();
    for (i, (d, f)) in rows.iter().rev().enumerate() {
        let cx = r.left() + (i as f32 + 0.5) * step_x;
        if hovered_idx == Some(i) {
            let band = Rect::from_min_max(
                pos2(r.left() + i as f32 * step_x + 1., r.top()),
                pos2(r.left() + (i + 1) as f32 * step_x - 1., r.bottom()),
            );
            painter.rect_filled(band, 4, p.surface_alt.gamma_multiply(0.75));
        }
        let scale_y = r.height() / max as f32;
        let down_h = f.down as f32 * scale_y;
        let up_h = f.up as f32 * scale_y;
        let mid = r.bottom() - down_h;
        if f.down > 0 {
            let corner = if f.up == 0 {
                CornerRadius {
                    nw: 4,
                    ne: 4,
                    sw: 1,
                    se: 1,
                }
            } else {
                CornerRadius::same(1)
            };
            painter.rect_filled(
                Rect::from_min_size(pos2(cx - width * 0.5, mid), vec2(width, down_h.max(1.5))),
                corner,
                p.blue,
            );
        }
        if f.up > 0 {
            let top = (mid - up_h).max(r.top());
            let corner = CornerRadius {
                nw: 4,
                ne: 4,
                sw: 1,
                se: 1,
            };
            painter.rect_filled(
                Rect::from_min_size(
                    pos2(cx - width * 0.5, top),
                    vec2(width, (mid - top).max(1.5)),
                ),
                corner,
                p.green,
            );
        }
        let label_x = cx.clamp(r.left() + 34., r.right() - 34.);
        if label_x - 34. >= label_end {
            painter.text(
                pos2(label_x, r.bottom() + 14.),
                Align2::CENTER_CENTER,
                d,
                font_regular(11.5),
                p.muted,
            );
            label_end = label_x + 42.;
        }
    }

    if let Some(idx) = hovered_idx
        && let Some((d, f)) = rows.iter().rev().nth(idx)
    {
        resp.on_hover_ui_at_pointer(|ui| {
            ui.spacing_mut().item_spacing.y = 4.;
            ui.label(RichText::new(d).font(font_semibold(13.)).color(p.text));
            for (label, val, c) in [
                ("下载", f.down, p.blue),
                ("上传", f.up, p.green),
                ("合计", f.total(), p.text),
            ] {
                ui.horizontal(|ui| {
                    let (dot, _) = ui.allocate_exact_size(vec2(7., 7.), Sense::hover());
                    ui.painter().circle_filled(dot.center(), 3., c);
                    ui.label(RichText::new(label).font(font_regular(12.5)).color(p.sub));
                    ui.label(
                        RichText::new(bytes(val))
                            .font(font_medium(12.5))
                            .color(p.text),
                    );
                });
            }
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
