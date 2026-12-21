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

fn dashed_hline(painter: &Painter, x_range: Rangef, y: f32, stroke: Stroke) {
    let mut x = x_range.min;
    let dash = 4.0;
    let gap = 4.0;
    while x < x_range.max {
        let end = (x + dash).min(x_range.max);
        painter.line_segment([pos2(x, y), pos2(end, y)], stroke);
        x += dash + gap;
    }
}

/// Non-overshooting Fritsch-Carlson monotone cubic Hermite interpolation
/// for sparse archived segments so curves flow smoothly without dipping below zero.
fn smooth_run(pts: &[Pos2], y_min: f32, y_max: f32) -> Vec<Pos2> {
    if pts.len() < 3 {
        return pts.to_vec();
    }
    let n = pts.len();
    let mut dx = vec![0.0_f32; n - 1];
    let mut m = vec![0.0_f32; n - 1];
    for i in 0..n - 1 {
        dx[i] = (pts[i + 1].x - pts[i].x).max(0.01);
        m[i] = (pts[i + 1].y - pts[i].y) / dx[i];
    }
    let mut tangents = vec![0.0_f32; n];
    tangents[0] = m[0];
    tangents[n - 1] = m[n - 2];
    for i in 1..n - 1 {
        if m[i - 1] * m[i] <= 0. {
            tangents[i] = 0.;
        } else {
            tangents[i] = (m[i - 1] + m[i]) * 0.5;
        }
    }
    for i in 0..n - 1 {
        if m[i].abs() < 1e-6 {
            tangents[i] = 0.;
            tangents[i + 1] = 0.;
        } else {
            let a = tangents[i] / m[i];
            let b = tangents[i + 1] / m[i];
            let s = a * a + b * b;
            if s > 9.0 {
                let tau = 3.0 / s.sqrt();
                tangents[i] = tau * a * m[i];
                tangents[i + 1] = tau * b * m[i];
            }
        }
    }
    let mut out = Vec::with_capacity(n * 5);
    for i in 0..n - 1 {
        let p0 = pts[i];
        let p1 = pts[i + 1];
        let h = dx[i];
        let steps = if h > 16. {
            6
        } else if h > 6. {
            3
        } else {
            1
        };
        for s in 0..steps {
            let t = s as f32 / steps as f32;
            let t2 = t * t;
            let t3 = t2 * t;
            let h00 = 2. * t3 - 3. * t2 + 1.;
            let h10 = t3 - 2. * t2 + t;
            let h01 = -2. * t3 + 3. * t2;
            let h11 = t3 - t2;
            let y = (h00 * p0.y + h10 * h * tangents[i] + h01 * p1.y + h11 * h * tangents[i + 1])
                .clamp(y_min, y_max);
            out.push(pos2(p0.x + h * t, y));
        }
    }
    out.push(pts[n - 1]);
    out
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
    let first_in = series.partition_point(|v| v.0 < start);
    let end_in = series.partition_point(|v| v.0 <= end);
    // Include one leading anchor point (up to 60s before `start`) so the left edge interpolates cleanly.
    let mut visible: Vec<(i64, Flow)> = Vec::with_capacity(end_in.saturating_sub(first_in) + 1);
    if first_in > 0 && first_in < end_in {
        let prev = series[first_in - 1];
        let next = series[first_in];
        if start - prev.0 <= 60 && next.0 - prev.0 <= 120 && next.0 > start {
            let frac = (start - prev.0) as f64 / (next.0 - prev.0) as f64;
            let lerp_u64 =
                |a: u64, b: u64| (a as f64 + (b as f64 - a as f64) * frac).round() as u64;
            visible.push((
                start,
                Flow {
                    down: lerp_u64(prev.1.down, next.1.down),
                    up: lerp_u64(prev.1.up, next.1.up),
                },
            ));
        }
    }
    visible.extend_from_slice(&series[first_in..end_in]);

    let peak = visible
        .iter()
        .map(|v| v.1.down.max(v.1.up))
        .max()
        .unwrap_or(0);
    let (unit, step, max) = speed_scale(if peak == 0 { 1024 } else { peak });
    let r = Rect::from_min_max(area.min + vec2(60., 12.), area.max - vec2(16., 26.));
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
        if i == 0 {
            painter.hline(r.x_range(), gy, Stroke::new(1., p.edge));
        } else {
            dashed_hline(
                painter,
                r.x_range(),
                gy,
                Stroke::new(
                    1.,
                    p.edge_subtle.gamma_multiply(if p.dark { 1.0 } else { 0.9 }),
                ),
            );
        }
    }

    let divisions = if r.width() >= 820. {
        if minutes == 15 { 15 } else { 10 }
    } else if r.width() >= 540. {
        if minutes % 10 == 0 { 6 } else { 5 }
    } else {
        5
    };
    for i in 0..=divisions {
        let t = start + i * (end - start) / divisions;
        let lx = x(t).clamp(r.left() + 14., area.right() - 18.);
        painter.text(
            pos2(lx, r.bottom() + 16.),
            Align2::CENTER_CENTER,
            format_time(t, "%H:%M"),
            font_regular(12.),
            p.muted,
        );
    }

    if visible.is_empty() {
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

    let live = |t| live_since.is_some_and(|since| t >= since);
    for (down, color) in [(true, p.blue), (false, p.green)] {
        let mut mesh = Mesh::default();
        let mut lines = Vec::new();
        let point = |t, f: Flow| pos2(x(t), y(if down { f.down } else { f.up }));
        let top_alpha = if down {
            if p.dark { 0.28 } else { 0.22 }
        } else if p.dark {
            0.22
        } else {
            0.16
        };
        let mid_alpha = top_alpha * 0.28;

        for run in visible.chunk_by(|a, b| {
            let dt = b.0 - a.0;
            if live(a.0) {
                dt <= 3
            } else if live(b.0) {
                // Bridge archived minute bucket seamlessly into live 1-second samples.
                dt <= 125
            } else {
                dt <= 65
            }
        }) {
            let raw_pts: Vec<Pos2> = run.iter().map(|&(t, f)| point(t, f)).collect();
            let line = smooth_run(&raw_pts, r.top(), r.bottom());
            // Two-stop exponential vertical fade mesh (top -> 55% mid -> bottom).
            for (idx, &pt) in line.iter().enumerate() {
                let mid_y = pt.y + (r.bottom() - pt.y) * 0.55;
                let k = mesh.vertices.len() as u32;
                mesh.colored_vertex(pt, color.gamma_multiply(top_alpha));
                mesh.colored_vertex(pos2(pt.x, mid_y), color.gamma_multiply(mid_alpha));
                mesh.colored_vertex(pos2(pt.x, r.bottom()), color.gamma_multiply(0.0));
                if idx > 0 {
                    // Upper quad (top..mid)
                    mesh.add_triangle(k - 3, k - 2, k);
                    mesh.add_triangle(k - 2, k + 1, k);
                    // Lower quad (mid..bottom)
                    mesh.add_triangle(k - 2, k - 1, k + 1);
                    mesh.add_triangle(k - 1, k + 2, k + 1);
                }
            }
            if line.len() > 1 {
                lines.push(Shape::line(line, Stroke::new(2., color)));
            } else if let Some(&pt) = line.first() {
                lines.push(Shape::circle_filled(pt, 2.2, color));
            }
        }
        painter.add(Shape::mesh(mesh));
        painter.extend(lines);
        if let Some(&(t, f)) = visible.last() {
            let tip = point(t, f);
            painter.circle_filled(tip, 7.5, color.gamma_multiply(0.22));
            painter.circle(tip, 4.2, color, Stroke::new(1.6, p.panel));
        }
    }

    if let Some(pos) = response.hover_pos()
        && r.contains(pos)
    {
        let k = visible.partition_point(|v| x(v.0) < pos.x);
        let near = &visible[k.saturating_sub(1)..(k + 1).min(visible.len())];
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
    ui.horizontal(|ui| {
        ui.label(
            RichText::new("流量趋势")
                .font(font_semibold(14.))
                .color(p.text),
        );
        ui.label(
            RichText::new("仅汇总有采样记录的日期")
                .font(font_regular(12.))
                .color(p.muted),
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
    let r = Rect::from_min_max(area.min + vec2(58., 8.), area.max - vec2(10., 24.));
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
        if i == 0 {
            painter.hline(r.x_range(), gy, Stroke::new(1., p.edge));
        } else {
            dashed_hline(painter, r.x_range(), gy, Stroke::new(1., p.edge_subtle));
        }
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
        let is_hovered = hovered_idx == Some(i);
        if is_hovered {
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
        let down_c = if is_hovered {
            p.blue.gamma_multiply(1.12)
        } else {
            p.blue
        };
        let up_c = if is_hovered {
            p.green.gamma_multiply(1.12)
        } else {
            p.green
        };

        if f.down > 0 {
            let corner = if f.up == 0 {
                CornerRadius {
                    nw: 4,
                    ne: 4,
                    sw: 0,
                    se: 0,
                }
            } else {
                CornerRadius::ZERO
            };
            painter.rect_filled(
                Rect::from_min_size(pos2(cx - width * 0.5, mid), vec2(width, down_h.max(1.5))),
                corner,
                down_c,
            );
        }
        if f.up > 0 {
            let top = (mid - up_h).max(r.top());
            let corner = CornerRadius {
                nw: 4,
                ne: 4,
                sw: 0,
                se: 0,
            };
            painter.rect_filled(
                Rect::from_min_size(
                    pos2(cx - width * 0.5, top),
                    vec2(width, (mid - top).max(1.5)),
                ),
                corner,
                up_c,
            );
        }

        // Format daily YYYY-MM-DD ticks compactly as MM-DD to avoid crowding.
        let tick_label = if d.len() == 10 && d.as_bytes()[4] == b'-' && d.as_bytes()[7] == b'-' {
            &d[5..]
        } else {
            d.as_str()
        };
        let half_w = 24.;
        let label_x = cx.clamp(r.left() + half_w, r.right() - half_w);
        if label_x - half_w >= label_end {
            painter.text(
                pos2(label_x, r.bottom() + 14.),
                Align2::CENTER_CENTER,
                tick_label,
                font_regular(11.5),
                if is_hovered { p.text } else { p.muted },
            );
            label_end = label_x + half_w + 10.;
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
