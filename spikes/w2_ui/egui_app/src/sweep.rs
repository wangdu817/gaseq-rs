use eframe::egui::{self, Color32, Pos2, Rect, Stroke};
use std::fmt::Write;
use std::path::Path;

fn limits(axis: usize, log: bool) -> (f64, f64) {
    match (axis, log) {
        (1, false) => (500.0, 2250.0),
        (2, false) => (-0.000025, 0.002),
        (1, true) => (100.0, 10000.0),
        _ => (1e-9, 0.01),
    }
}

fn map_y(y: f64, axis: usize, log: bool) -> Option<f32> {
    let (low, high) = limits(axis, log);
    if log && y <= 0.0 {
        return None;
    }
    let fraction = if log {
        (y.log10() - low.log10()) / (high.log10() - low.log10())
    } else {
        (y - low) / (high - low)
    };
    Some(fraction as f32)
}

fn ticks(axis: usize, log: bool) -> Vec<f64> {
    if log {
        let (low, high) = limits(axis, log);
        ((low.log10().round() as i32)..=(high.log10().round() as i32))
            .map(|power| 10f64.powi(power))
            .collect()
    } else if axis == 1 {
        vec![500., 1000., 1500., 2000.]
    } else {
        vec![0., 0.0005, 0.001, 0.0015, 0.002]
    }
}

fn tick_text(value: f64, axis: usize, log: bool) -> String {
    if axis == 1 && !log {
        format!("{value:.0}")
    } else {
        format!("{value:.1e}")
    }
}
fn palette(light: bool) -> [Color32; 2] {
    if light {
        [
            Color32::from_rgb(21, 90, 158),
            Color32::from_rgb(138, 68, 32),
        ]
    } else {
        [
            Color32::from_rgb(139, 196, 255),
            Color32::from_rgb(255, 193, 142),
        ]
    }
}
fn hex(c: Color32) -> String {
    format!("#{:02x}{:02x}{:02x}", c.r(), c.g(), c.b())
}

pub fn show(ui: &mut egui::Ui, data: &[[f64; 3]], log: bool) -> Option<usize> {
    let (rect, response) = ui.allocate_exact_size(
        egui::vec2(
            ui.available_width(),
            (ui.available_height() - 24.0).max(180.0),
        ),
        egui::Sense::hover(),
    );
    let plot = Rect::from_min_max(
        rect.min + egui::vec2(86., 65.),
        rect.max - egui::vec2(104., 44.),
    );
    let fg = ui.visuals().text_color();
    let colors = palette(!ui.visuals().dark_mode);
    let painter = ui.painter_at(rect);
    let font = egui::FontId::monospace(12.);
    painter.rect_filled(rect, 6., ui.visuals().extreme_bg_color);
    painter.text(
        egui::pos2(rect.center().x, rect.top() + 43.),
        egui::Align2::CENTER_CENTER,
        "SAMPLE",
        egui::FontId::proportional(17.),
        fg,
    );
    for (idx, name) in ["T (K)", "X_OH (-)"].iter().enumerate() {
        let x = if idx == 0 { plot.left() } else { plot.right() };
        let legend_x = rect.center().x - 104. + idx as f32 * 132.;
        let color = colors[idx];
        let segment = [
            egui::pos2(legend_x, rect.top() + 17.),
            egui::pos2(legend_x + 28., rect.top() + 17.),
        ];
        if idx == 0 {
            painter.line_segment(segment, Stroke::new(2., color));
        } else {
            painter.extend(egui::Shape::dashed_line(
                &segment,
                Stroke::new(2., color),
                6.,
                4.,
            ));
        }
        painter.text(
            segment[1] + egui::vec2(6., 0.),
            egui::Align2::LEFT_CENTER,
            name,
            font.clone(),
            color,
        );
        painter.text(
            egui::pos2(x, plot.top() - 13.),
            egui::Align2::CENTER_CENTER,
            name,
            font.clone(),
            color,
        );
        painter.line_segment(
            [egui::pos2(x, plot.top()), egui::pos2(x, plot.bottom())],
            Stroke::new(1., color),
        );
        for value in ticks(idx + 1, log) {
            let y = plot.bottom() - map_y(value, idx + 1, log).unwrap() * plot.height();
            let label_x = if idx == 0 { x - 7. } else { x + 7. };
            let align = if idx == 0 {
                egui::Align2::RIGHT_CENTER
            } else {
                egui::Align2::LEFT_CENTER
            };
            if idx == 0 {
                painter.line_segment(
                    [egui::pos2(plot.left(), y), egui::pos2(plot.right(), y)],
                    Stroke::new(1., ui.visuals().widgets.noninteractive.bg_stroke.color),
                );
            }
            painter.text(
                egui::pos2(label_x, y),
                align,
                tick_text(value, idx + 1, log),
                font.clone(),
                fg,
            );
        }
        let mut points = Vec::new();
        let flush = |p: &mut Vec<Pos2>| {
            if p.len() > 1 {
                if idx == 0 {
                    painter.add(egui::Shape::line(std::mem::take(p), Stroke::new(2., color)));
                } else {
                    painter.extend(egui::Shape::dashed_line(p, Stroke::new(2., color), 6., 4.));
                }
            }
            p.clear();
        };
        for row in data {
            if let Some(y) = map_y(row[idx + 1], idx + 1, log) {
                points.push(egui::pos2(
                    plot.left() + row[0] as f32 / 999. * plot.width(),
                    plot.bottom() - y * plot.height(),
                ));
            } else {
                flush(&mut points);
            }
        }
        flush(&mut points);
    }
    for i in [0, 200, 400, 600, 800, 999] {
        let x = plot.left() + i as f32 / 999. * plot.width();
        painter.text(
            egui::pos2(x, plot.bottom() + 8.),
            egui::Align2::CENTER_TOP,
            i,
            font.clone(),
            fg,
        );
    }
    painter.text(
        egui::pos2(plot.center().x, rect.bottom() - 6.),
        egui::Align2::CENTER_BOTTOM,
        "Point",
        font,
        fg,
    );
    if let Some(pointer) = response.hover_pos().filter(|p| plot.contains(*p)) {
        let i = ((pointer.x - plot.left()) / plot.width() * 999.).round() as usize;
        let x = plot.left() + i as f32 / 999. * plot.width();
        painter.line_segment(
            [egui::pos2(x, plot.top()), egui::pos2(x, plot.bottom())],
            Stroke::new(1., fg),
        );
        painter.line_segment(
            [
                egui::pos2(plot.left(), pointer.y),
                egui::pos2(plot.right(), pointer.y),
            ],
            Stroke::new(1., fg),
        );
        return Some(i);
    }
    None
}

pub fn svg(data: &[[f64; 3]], log: bool) -> String {
    let mut out = String::from(
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="1200" height="800" viewBox="0 0 1200 800">
<rect width="1200" height="800" fill="#fcfdff"/>
<g font-family="Segoe UI, sans-serif" font-size="15" fill="#182636">
<text x="600" y="60" text-anchor="middle" font-size="20" font-weight="bold">SAMPLE</text>
<text x="600" y="774" text-anchor="middle">Point</text>"##,
    );
    let x = |i: f64| 103. + i * 990. / 999.;
    let y = |value: f64, axis| map_y(value, axis, log).map(|p| 730. - p * 625.);
    for i in [0, 200, 400, 600, 800, 999] {
        write!(
            out,
            r#"<text x="{:.2}" y="752" text-anchor="middle">{i}</text>"#,
            x(i as f64)
        )
        .unwrap();
    }
    for (idx, name) in ["T (K)", "X_OH (-)"].iter().enumerate() {
        let axis = idx + 1;
        let color = hex(palette(true)[idx]);
        let axis_x = if idx == 0 { 103. } else { 1093. };
        let label_x = if idx == 0 { 95. } else { 1101. };
        let anchor = if idx == 0 { "end" } else { "start" };
        let dash = if idx == 0 {
            ""
        } else {
            r#" stroke-dasharray="6 4""#
        };
        let legend_x = 487 + idx * 133;
        write!(
            out,
            r#"<path d="M{legend_x} 24 h28" stroke="{color}" stroke-width="2"{dash}/>
<text x="{}" y="29" fill="{color}">{name}</text>
<text x="{axis_x}" y="90" text-anchor="middle" fill="{color}">{name}</text>
<path d="M{axis_x} 105 V730" stroke="{color}" fill="none"/>"#,
            legend_x + 36
        )
        .unwrap();
        for value in ticks(axis, log) {
            let pos = y(value, axis).unwrap();
            if idx == 0 {
                write!(out, r##"<path d="M103 {pos:.2} H1093" stroke="#c7d2df"/>"##).unwrap();
            }
            write!(
                out,
                r#"<text x="{label_x}" y="{:.2}" text-anchor="{anchor}">{}</text>"#,
                pos + 5.,
                tick_text(value, axis, log)
            )
            .unwrap();
        }
        let mut path = String::new();
        let mut next = 'M';
        for row in data {
            if let Some(pos) = y(row[axis], axis) {
                write!(path, "{next}{:.2} {pos:.2} ", x(row[0])).unwrap();
                next = 'L';
            } else {
                next = 'M';
            }
        }
        write!(out,r#"<path id="series-{axis}" d="{path}" fill="none" stroke="{color}" stroke-width="2"{dash}/>"#).unwrap();
    }
    out.push_str("</g></svg>");
    out
}

pub fn export(
    data: &[[f64; 3]],
    log: bool,
    dir: &Path,
    png: bool,
) -> Result<(), Box<dyn std::error::Error>> {
    let svg = svg(data, log);
    if png {
        let mut options = resvg::usvg::Options::default();
        options.fontdb_mut().load_system_fonts();
        let tree = resvg::usvg::Tree::from_str(&svg, &options)?;
        let mut pixmap =
            resvg::tiny_skia::Pixmap::new(2400, 1600).ok_or("Could not allocate export buffer")?;
        resvg::render(
            &tree,
            resvg::tiny_skia::Transform::from_scale(2., 2.),
            &mut pixmap.as_mut(),
        );
        pixmap.save_png(dir.join("egui_sweep.png"))?;
    } else {
        std::fs::write(dir.join("egui_sweep.svg"), svg)?;
    }
    Ok(())
}
