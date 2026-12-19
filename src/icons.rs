//! Hand-drawn vector icons, painted with egui primitives so the app has no
//! external icon font dependency and every glyph follows the monochrome theme.
#![allow(dead_code)] // reusable helpers kept for completeness and tests

use eframe::egui::{Align2, Color32, FontId, Painter, Pos2, Rect, Shape, Stroke, StrokeKind, Vec2, vec2};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Icon {
    Move,
    SelectRect,
    SelectEllipse,
    Lasso,
    Wand,
    CloneStamp,
    DodgeBurn,
    Brush,
    Eraser,
    Bucket,
    Gradient,
    Line,
    Rect,
    Ellipse,
    Text,
    Eyedropper,
    Hand,
    Zoom,
    New,
    Open,
    Save,
    Export,
    Undo,
    Redo,
    Fit,
    Plus,
    Minus,
    Trash,
    Duplicate,
    Eye,
    EyeOff,
    ArrowUp,
    ArrowDown,
    MergeDown,
    Swap,
    Reset,
    ChevronDown,
    Check,
    Close,
    ZoomIn,
    ZoomOut,
    Play,
    Pause,
    StepBack,
    StepForward,
    Onion,
}

fn arc_pts(center: Pos2, rx: f32, ry: f32, a0: f32, a1: f32, n: usize) -> Vec<Pos2> {
    (0..=n)
        .map(|i| {
            let t = a0 + (a1 - a0) * i as f32 / n as f32;
            center + vec2(t.cos() * rx, t.sin() * ry)
        })
        .collect()
}

pub fn paint_icon(p: &Painter, rect: Rect, icon: Icon, color: Color32, weight: f32) {
    let s = rect.width().min(rect.height());
    let o = rect.center() - Vec2::splat(s * 0.5);
    let pt = move |x: f32, y: f32| -> Pos2 { o + vec2(x * s, y * s) };
    let st = Stroke::new(weight, color);
    let line = |pts: Vec<Pos2>| {
        p.add(Shape::line(pts, st));
    };
    let closed = |pts: Vec<Pos2>| {
        let mut v = pts.clone();
        if let Some(first) = v.first().copied() {
            v.push(first);
        }
        p.add(Shape::line(v, st));
    };
    let circle_stroke = |cx: f32, cy: f32, r: f32, w: f32| {
        p.add(Shape::ellipse_stroke(pt(cx, cy), Vec2::splat(r * s), Stroke::new(w, color)));
    };
    let dot = |cx: f32, cy: f32, r: f32| {
        p.circle_filled(pt(cx, cy), r * s, color);
    };
    let rrect_stroke = |x0: f32, y0: f32, x1: f32, y1: f32, r: f32, w: f32| {
        p.rect_stroke(
            Rect::from_min_max(pt(x0, y0), pt(x1, y1)),
            r * s,
            Stroke::new(w, color),
            StrokeKind::Inside,
        );
    };
    let rrect_fill = |x0: f32, y0: f32, x1: f32, y1: f32, r: f32| {
        p.rect_filled(Rect::from_min_max(pt(x0, y0), pt(x1, y1)), r * s, color);
    };
    let dim = |f: f32| -> Color32 {
        Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), (color.a() as f32 * f).clamp(0.0, 255.0) as u8)
    };
    let with_alpha = |f: f32| -> Color32 {
        Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), (color.a() as f32 * f).clamp(0.0, 255.0) as u8)
    };

    match icon {
        Icon::Move => {
            line(vec![pt(0.16, 0.5), pt(0.84, 0.5)]);
            line(vec![pt(0.5, 0.16), pt(0.5, 0.84)]);
            line(vec![pt(0.29, 0.39), pt(0.16, 0.5), pt(0.29, 0.61)]);
            line(vec![pt(0.71, 0.39), pt(0.84, 0.5), pt(0.71, 0.61)]);
            line(vec![pt(0.39, 0.29), pt(0.5, 0.16), pt(0.61, 0.29)]);
            line(vec![pt(0.39, 0.71), pt(0.5, 0.84), pt(0.61, 0.71)]);
        }
        Icon::SelectRect => {
            // dashed rounded rectangle
            let corners = [(0.16, 0.2), (0.84, 0.2), (0.84, 0.8), (0.16, 0.8)];
            for i in 0..4 {
                let a = pt(corners[i].0, corners[i].1);
                let b = pt(corners[(i + 1) % 4].0, corners[(i + 1) % 4].1);
                let dashes = 4;
                for k in 0..dashes {
                    let t0 = k as f32 / dashes as f32 + 0.02;
                    let t1 = t0 + 0.65 / dashes as f32;
                    line(vec![a + (b - a) * t0, a + (b - a) * t1.min(0.98)]);
                }
            }
        }
        Icon::SelectEllipse => {
            let dashes = 10;
            for k in 0..dashes {
                let a0 = k as f32 / dashes as f32 * std::f32::consts::TAU + 0.06;
                let a1 = a0 + 0.65 / dashes as f32 * std::f32::consts::TAU;
                let pts = arc_pts(pt(0.5, 0.5), 0.33 * s, 0.3 * s, a0, a1, 3);
                line(pts);
            }
        }
        Icon::Lasso => {
            // A loose loop with a little dangling tail.
            let loop_pts = arc_pts(pt(0.5, 0.42), 0.30 * s, 0.22 * s, 0.55, 5.75, 18);
            line(loop_pts);
            line(vec![pt(0.31, 0.6), pt(0.27, 0.74), pt(0.36, 0.84)]);
            dot(0.37, 0.85, 0.045);
        }
        Icon::Wand => {
            line(vec![pt(0.2, 0.82), pt(0.62, 0.4)]);
            line(vec![pt(0.55, 0.33), pt(0.69, 0.47)]);
            // Sparkles around the tip.
            let spark = |cx: f32, cy: f32, r: f32| {
                line(vec![pt(cx - r, cy), pt(cx + r, cy)]);
                line(vec![pt(cx, cy - r), pt(cx, cy + r)]);
            };
            spark(0.76, 0.26, 0.11);
            spark(0.84, 0.52, 0.06);
            spark(0.52, 0.18, 0.055);
        }
        Icon::CloneStamp => {
            // Rubber stamp: knob, neck and base.
            circle_stroke(0.5, 0.28, 0.1, weight);
            line(vec![pt(0.42, 0.38), pt(0.38, 0.58)]);
            line(vec![pt(0.58, 0.38), pt(0.62, 0.58)]);
            rrect_stroke(0.2, 0.58, 0.8, 0.78, 0.06, weight);
            line(vec![pt(0.3, 0.86), pt(0.7, 0.86)]);
        }
        Icon::DodgeBurn => {
            // Sun-like tonal dial.
            circle_stroke(0.5, 0.5, 0.15, weight);
            for k in 0..8 {
                let a = k as f32 / 8.0 * std::f32::consts::TAU + 0.39;
                let d = vec2(a.cos(), a.sin());
                let c = pt(0.5, 0.5);
                line(vec![c + d * 0.24 * s, c + d * 0.34 * s]);
            }
        }
        Icon::Brush => {
            line(vec![pt(0.82, 0.18), pt(0.46, 0.54)]);
            line(vec![pt(0.39, 0.5), pt(0.5, 0.61)]);
            dot(0.31, 0.7, 0.105);
            line(vec![pt(0.14, 0.86), pt(0.19, 0.88)]);
        }
        Icon::Eraser => {
            closed(vec![pt(0.2, 0.6), pt(0.54, 0.22), pt(0.82, 0.46), pt(0.48, 0.84)]);
            line(vec![pt(0.37, 0.41), pt(0.65, 0.65)]);
            line(vec![pt(0.5, 0.88), pt(0.88, 0.88)]);
        }
        Icon::Bucket => {
            p.add(Shape::convex_polygon(
                vec![pt(0.46, 0.14), pt(0.28, 0.52), pt(0.64, 0.52)],
                color,
                Stroke::NONE,
            ));
            p.circle_filled(pt(0.46, 0.62), 0.2 * s, color);
            let arc = arc_pts(pt(0.46, 0.56), 0.3 * s, 0.3 * s, 3.5, 5.9, 10);
            p.add(Shape::line(arc, Stroke::new(weight, color)));
        }
        Icon::Gradient => {
            rrect_stroke(0.14, 0.2, 0.86, 0.8, 0.1, weight);
            for i in 0..4 {
                let x0 = 0.24 + i as f32 * 0.11;
                let f = [0.95, 0.68, 0.42, 0.2][i];
                p.rect_filled(
                    Rect::from_min_max(pt(x0, 0.32), pt(x0 + 0.085, 0.68)),
                    0.02 * s,
                    with_alpha(f),
                );
            }
        }
        Icon::Line => {
            line(vec![pt(0.24, 0.76), pt(0.76, 0.24)]);
            dot(0.22, 0.78, 0.085);
            dot(0.78, 0.22, 0.085);
        }
        Icon::Rect => rrect_stroke(0.16, 0.22, 0.84, 0.78, 0.09, weight),
        Icon::Ellipse => circle_stroke(0.5, 0.5, 0.32, weight),
        Icon::Text => {
            p.text(
                pt(0.5, 0.5) + vec2(0.0, -0.02 * s),
                Align2::CENTER_CENTER,
                "T",
                FontId::new(s * 0.98, eframe::egui::FontFamily::Proportional),
                color,
            );
        }
        Icon::Eyedropper => {
            line(vec![pt(0.28, 0.72), pt(0.62, 0.38)]);
            line(vec![pt(0.28, 0.72), pt(0.62, 0.38)]);
            p.add(Shape::ellipse_stroke(pt(0.6, 0.4), Vec2::splat(0.26 * s), Stroke::new(weight * 2.6, color)));
            dot(0.74, 0.24, 0.14);
            line(vec![pt(0.2, 0.8), pt(0.3, 0.7)]);
            dot(0.19, 0.83, 0.055);
        }
        Icon::Hand => {
            rrect_stroke(0.35, 0.5, 0.67, 0.88, 0.11, weight);
            for (x, top) in [(0.37, 0.36), (0.45, 0.22), (0.53, 0.18), (0.61, 0.28)] {
                line(vec![pt(x, top), pt(x, 0.56)]);
            }
            line(vec![pt(0.35, 0.66), pt(0.21, 0.54)]);
            line(vec![pt(0.67, 0.74), pt(0.8, 0.66)]);
        }
        Icon::Zoom => {
            circle_stroke(0.43, 0.43, 0.23, weight);
            p.add(Shape::line(vec![pt(0.61, 0.61), pt(0.83, 0.83)], Stroke::new(weight * 1.5, color)));
        }
        Icon::ZoomIn => {
            circle_stroke(0.43, 0.43, 0.23, weight);
            p.add(Shape::line(vec![pt(0.61, 0.61), pt(0.83, 0.83)], Stroke::new(weight * 1.5, color)));
            line(vec![pt(0.43, 0.33), pt(0.43, 0.53)]);
            line(vec![pt(0.33, 0.43), pt(0.53, 0.43)]);
        }
        Icon::ZoomOut => {
            circle_stroke(0.43, 0.43, 0.23, weight);
            p.add(Shape::line(vec![pt(0.61, 0.61), pt(0.83, 0.83)], Stroke::new(weight * 1.5, color)));
            line(vec![pt(0.33, 0.43), pt(0.53, 0.43)]);
        }
        Icon::Fit => {
            line(vec![pt(0.14, 0.36), pt(0.14, 0.14), pt(0.36, 0.14)]);
            line(vec![pt(0.64, 0.14), pt(0.86, 0.14), pt(0.86, 0.36)]);
            line(vec![pt(0.14, 0.64), pt(0.14, 0.86), pt(0.36, 0.86)]);
            line(vec![pt(0.64, 0.86), pt(0.86, 0.86), pt(0.86, 0.64)]);
        }
        Icon::New => {
            closed(vec![pt(0.26, 0.12), pt(0.58, 0.12), pt(0.78, 0.32), pt(0.78, 0.88), pt(0.26, 0.88)]);
            line(vec![pt(0.58, 0.12), pt(0.58, 0.32), pt(0.78, 0.32)]);
            line(vec![pt(0.52, 0.5), pt(0.52, 0.74)]);
            line(vec![pt(0.4, 0.62), pt(0.64, 0.62)]);
        }
        Icon::Open => {
            rrect_fill(0.12, 0.24, 0.46, 0.44, 0.05);
            rrect_fill(0.12, 0.34, 0.88, 0.84, 0.09);
            p.rect_stroke(
                Rect::from_min_max(pt(0.24, 0.46), pt(0.76, 0.74)),
                0.04 * s,
                Stroke::new(weight, dim(0.55)),
                StrokeKind::Inside,
            );
        }
        Icon::Save => {
            rrect_stroke(0.14, 0.14, 0.86, 0.86, 0.12, weight);
            rrect_stroke(0.32, 0.14, 0.64, 0.4, 0.03, weight);
            rrect_stroke(0.3, 0.56, 0.7, 0.86, 0.05, weight);
        }
        Icon::Export => {
            line(vec![pt(0.5, 0.7), pt(0.5, 0.14)]);
            line(vec![pt(0.33, 0.31), pt(0.5, 0.14), pt(0.67, 0.31)]);
            line(vec![pt(0.14, 0.56), pt(0.14, 0.86), pt(0.86, 0.86), pt(0.86, 0.56)]);
        }
        Icon::Undo | Icon::Redo | Icon::Reset => {
            let mirror = |mut pts: Vec<Pos2>| -> Vec<Pos2> {
                if matches!(icon, Icon::Redo) {
                    for q in &mut pts {
                        q.x = 2.0 * pt(0.5, 0.5).x - q.x;
                    }
                }
                pts
            };
            let (a0, a1) = match icon {
                Icon::Reset => (0.6, 5.9),
                _ => (3.65, 7.5),
            };
            let pts = mirror(arc_pts(pt(0.5, 0.56), 0.26 * s, 0.26 * s, a0, a1, 16));
            let p0 = pts[0];
            let tangent = (pts[0] - pts[1]).normalized();
            let rot = |v: Vec2, ang: f32| vec2(v.x * ang.cos() - v.y * ang.sin(), v.x * ang.sin() + v.y * ang.cos());
            let back = if matches!(icon, Icon::Redo) { vec2(-1.0, 1.0) } else { vec2(1.0, 1.0) };
            let _ = back;
            let tip = tangent * 0.2 * s;
            line(pts);
            line(vec![p0, p0 + rot(tip, 0.55)]);
            line(vec![p0, p0 + rot(tip, -0.55)]);
            if matches!(icon, Icon::Reset) {
                dot(0.5, 0.56, 0.055);
            }
        }
        Icon::Plus => {
            line(vec![pt(0.5, 0.2), pt(0.5, 0.8)]);
            line(vec![pt(0.2, 0.5), pt(0.8, 0.5)]);
        }
        Icon::Minus => {
            line(vec![pt(0.2, 0.5), pt(0.8, 0.5)]);
        }
        Icon::Trash => {
            line(vec![pt(0.14, 0.28), pt(0.86, 0.28)]);
            line(vec![pt(0.38, 0.28), pt(0.38, 0.15), pt(0.62, 0.15), pt(0.62, 0.28)]);
            line(vec![pt(0.23, 0.28), pt(0.3, 0.86), pt(0.7, 0.86), pt(0.77, 0.28)]);
            line(vec![pt(0.42, 0.42), pt(0.44, 0.72)]);
            line(vec![pt(0.58, 0.42), pt(0.56, 0.72)]);
        }
        Icon::Duplicate => {
            rrect_stroke(0.14, 0.3, 0.62, 0.86, 0.09, weight);
            rrect_stroke(0.38, 0.14, 0.86, 0.7, 0.09, weight);
        }
        Icon::Eye => {
            p.add(Shape::ellipse_stroke(pt(0.5, 0.5), vec2(0.36 * s, 0.22 * s), st));
            dot(0.5, 0.5, 0.105);
        }
        Icon::EyeOff => {
            p.add(Shape::ellipse_stroke(pt(0.5, 0.5), vec2(0.36 * s, 0.22 * s), Stroke::new(weight, dim(0.55))));
            dot(0.5, 0.5, 0.085);
            p.add(Shape::line(vec![pt(0.2, 0.84), pt(0.8, 0.16)], Stroke::new(weight * 1.2, color)));
        }
        Icon::ArrowUp => {
            line(vec![pt(0.5, 0.36), pt(0.5, 0.84)]);
            line(vec![pt(0.24, 0.62), pt(0.5, 0.36), pt(0.76, 0.62)]);
        }
        Icon::ArrowDown => {
            line(vec![pt(0.5, 0.16), pt(0.5, 0.64)]);
            line(vec![pt(0.24, 0.38), pt(0.5, 0.64), pt(0.76, 0.38)]);
        }
        Icon::MergeDown => {
            line(vec![pt(0.5, 0.14), pt(0.5, 0.58)]);
            line(vec![pt(0.3, 0.4), pt(0.5, 0.6), pt(0.7, 0.4)]);
            line(vec![pt(0.2, 0.84), pt(0.8, 0.84)]);
        }
        Icon::Swap => {
            line(vec![pt(0.24, 0.36), pt(0.78, 0.36)]);
            line(vec![pt(0.63, 0.22), pt(0.79, 0.36), pt(0.63, 0.5)]);
            line(vec![pt(0.76, 0.68), pt(0.22, 0.68)]);
            line(vec![pt(0.37, 0.54), pt(0.21, 0.68), pt(0.37, 0.82)]);
        }
        Icon::ChevronDown => {
            line(vec![pt(0.26, 0.38), pt(0.5, 0.62), pt(0.74, 0.38)]);
        }
        Icon::Check => {
            line(vec![pt(0.2, 0.52), pt(0.42, 0.74), pt(0.82, 0.28)]);
        }
        Icon::Close => {
            line(vec![pt(0.22, 0.22), pt(0.78, 0.78)]);
            line(vec![pt(0.78, 0.22), pt(0.22, 0.78)]);
        }
        Icon::Play => {
            p.add(Shape::convex_polygon(vec![pt(0.3, 0.17), pt(0.85, 0.5), pt(0.3, 0.83)], color, Stroke::NONE));
        }
        Icon::Pause => {
            rrect_fill(0.25, 0.2, 0.42, 0.8, 0.04);
            rrect_fill(0.58, 0.2, 0.75, 0.8, 0.04);
        }
        Icon::StepBack => {
            rrect_fill(0.18, 0.2, 0.29, 0.8, 0.03);
            p.add(Shape::convex_polygon(vec![pt(0.84, 0.17), pt(0.84, 0.83), pt(0.38, 0.5)], color, Stroke::NONE));
        }
        Icon::StepForward => {
            rrect_fill(0.71, 0.2, 0.82, 0.8, 0.03);
            p.add(Shape::convex_polygon(vec![pt(0.16, 0.17), pt(0.62, 0.5), pt(0.16, 0.83)], color, Stroke::NONE));
        }
        Icon::Onion => {
            // two overlapping "cels": the current drawing and its ghost.
            rrect_stroke(0.1, 0.26, 0.58, 0.86, 0.09, weight);
            rrect_stroke(0.42, 0.14, 0.9, 0.74, 0.09, weight);
        }
    }
}
