//! Animated abstract background: soft color glows plus "silk" ribbons made of
//! many thin lines that drift, twist, grow and shrink slowly.
//!
//! Everything is drawn as vertex-colored meshes with additive blending, so
//! overlapping lines glow where they cross.

use std::f32::consts::TAU;

use eframe::egui::{Color32, Mesh, Painter, Pos2, Rect, Shape, Vec2};

use crate::settings::Palette;

/// Lines per ribbon.
const LINES: usize = 34;
/// Horizontal distance between curve points, in points.
const STEP: f32 = 8.0;
/// Global time scale: everything drifts slowly.
const SLOWNESS: f32 = 0.5;

pub struct Params<'a> {
    pub palette: &'a Palette,
    /// Animation phase in "seconds" (already scaled by speed).
    pub phase: f32,
    /// 0..1 overall brightness.
    pub intensity: f32,
    /// Frosted glass panes (rect, corner radius, opacity): lines behind them
    /// are drawn blurred.
    pub glass: &'a [(Rect, f32, f32)],
    /// Text straight on the background (rect, opacity): a soft halo in the
    /// background color goes behind each, so the lines never burn through.
    pub guards: &'a [(Rect, f32)],
}

/// How far lines spread behind glass, in points.
const BLUR: f32 = 14.0;

/// Signed distance from `p` to a rounded rectangle (negative inside).
fn rounded_sdf(p: Pos2, rect: Rect, radius: f32) -> f32 {
    let r = radius.min(rect.width() / 2.0).min(rect.height() / 2.0);
    let q = (p - rect.center()).abs() - (rect.size() / 2.0 - Vec2::splat(r));
    q.max(Vec2::ZERO).length() + q.x.max(q.y).min(0.0) - r
}

/// How blurred the background is at `p` (0 = sharp, 1 = full), and how far
/// a line may spread there without leaking out of its pane.
fn blur_at(p: Pos2, glass: &[(Rect, f32, f32)]) -> (f32, f32) {
    let mut best = (0.0f32, 0.0f32);
    for &(rect, radius, opacity) in glass {
        if !rect.expand(1.0).contains(p) {
            continue;
        }
        let d = rounded_sdf(p, rect, radius);
        let b = smooth(0.5 - d) * opacity;
        if b > best.0 {
            best = (b, (-d).clamp(0.0, BLUR));
        }
    }
    best
}

pub fn paint(painter: &Painter, rect: Rect, p: &Params) {
    painter.rect_filled(rect, 0.0, p.palette.background.color());
    if p.intensity <= 0.0 {
        return;
    }
    let mut mesh = Mesh::default();
    glows(&mut mesh, rect, p);
    for r in 0..3 {
        ribbon(&mut mesh, rect, p, r);
    }
    vignette(&mut mesh, rect, p.palette.background.color());
    painter.add(Shape::mesh(mesh));
    // Normal blending, on top of the additive lines: bounds the brightness
    // behind the text.
    for &(r, opacity) in p.guards {
        let shadow = eframe::egui::epaint::Shadow { offset: [0, 0], blur: 36, spread: 6, color: p.palette.background.alpha(215.0 / 255.0 * opacity) };
        painter.add(shadow.as_shape(r.expand(4.0), 10.0));
    }
}

/// Color along the gradient, t in 0..1 (wraps smoothly).
fn gradient(palette: &Palette, t: f32) -> [f32; 3] {
    let stops = palette.lines.map(|c| c.0.map(f32::from));
    let t = t.rem_euclid(1.0) * 3.0;
    let i = t.floor() as usize % 3;
    let f = smooth(t.fract());
    let (a, b) = (stops[i], stops[(i + 1) % 3]);
    [0, 1, 2].map(|k| a[k] + (b[k] - a[k]) * f)
}

fn smooth(x: f32) -> f32 {
    let x = x.clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}

/// Additive color with the given brightness (0..1).
fn glow_color(rgb: [f32; 3], brightness: f32) -> Color32 {
    let b = brightness.clamp(0.0, 1.0);
    Color32::from_rgba_premultiplied(
        (rgb[0] * b) as u8,
        (rgb[1] * b) as u8,
        (rgb[2] * b) as u8,
        0,
    )
}

/// Big, very soft color blobs drifting around.
fn glows(mesh: &mut Mesh, rect: Rect, p: &Params) {
    let t = p.phase * SLOWNESS;
    let size = rect.width().max(rect.height());
    let blobs = [
        (0.22 + 0.10 * (0.11 * t).sin(), 0.30 + 0.12 * (0.07 * t + 1.0).cos(), 0.55, 0.05),
        (0.78 + 0.08 * (0.09 * t + 2.0).cos(), 0.62 + 0.10 * (0.13 * t).sin(), 0.60, 0.45),
        (0.50 + 0.15 * (0.05 * t + 4.0).sin(), 0.95 + 0.05 * (0.10 * t).cos(), 0.50, 0.80),
    ];
    for (x, y, radius, hue) in blobs {
        let center = rect.min + Vec2::new(x * rect.width(), y * rect.height());
        let color = gradient(p.palette, hue + 0.05 * (0.03 * t).sin());
        radial(mesh, center, radius * size, color, 0.22 * p.intensity);
    }
}

/// Radial gradient from `brightness` at the center to nothing at `radius`.
fn radial(mesh: &mut Mesh, center: Pos2, radius: f32, rgb: [f32; 3], brightness: f32) {
    const SEGMENTS: usize = 64;
    // Rings: (radius fraction, brightness fraction) approximating a gaussian.
    const RINGS: [(f32, f32); 5] = [(0.0, 1.0), (0.25, 0.78), (0.5, 0.40), (0.75, 0.12), (1.0, 0.0)];
    let base = mesh.vertices.len() as u32;
    mesh.colored_vertex(center, glow_color(rgb, brightness));
    for &(rf, bf) in &RINGS[1..] {
        for s in 0..SEGMENTS {
            let a = s as f32 / SEGMENTS as f32 * TAU;
            let pos = center + Vec2::angled(a) * radius * rf;
            mesh.colored_vertex(pos, glow_color(rgb, brightness * bf));
        }
    }
    let seg = SEGMENTS as u32;
    for s in 0..seg {
        let n = (s + 1) % seg;
        mesh.add_triangle(base, base + 1 + s, base + 1 + n);
    }
    for ring in 0..(RINGS.len() as u32 - 2) {
        let a0 = base + 1 + ring * seg;
        let b0 = a0 + seg;
        for s in 0..seg {
            let n = (s + 1) % seg;
            mesh.add_triangle(a0 + s, b0 + s, b0 + n);
            mesh.add_triangle(a0 + s, b0 + n, a0 + n);
        }
    }
}

/// One silk ribbon: lines interpolated between two wandering edge curves,
/// with a slow twist so the ribbon folds over itself.
fn ribbon(mesh: &mut Mesh, rect: Rect, p: &Params, r: usize) {
    let t = p.phase * SLOWNESS;
    let rf = r as f32;
    let w = rect.width();
    let h = rect.height();
    let y0 = [0.32, 0.62, 0.86][r];
    let ribbon_gain = [1.0, 0.85, 0.55][r];
    // Ribbon thickness "breathes": grows and shrinks over ~20-30 s.
    let breathe = 0.55 + 0.45 * (0.23 * t + rf * 2.1).sin();
    let line_width = 0.6 + 1.0 * breathe;
    let ribbon_bright = (0.5 + 0.5 * (0.17 * t + rf * 1.3).sin()) * 0.6 + 0.4;

    // Center line of the ribbon, and its (breathing) width.
    let center = |x: f32| {
        y0 + 0.11 * (2.1 * x + 0.31 * t + rf * 1.7).sin()
            + 0.05 * (4.7 * x - 0.23 * t + rf * 3.1).sin()
    };
    let spread = |x: f32| {
        (0.08 + 0.16 * breathe) * (0.7 + 0.3 * (2.3 * x - 0.17 * t + rf).sin())
    };
    let hue_at = |x: f32| x * 0.55 + rf * 0.33 + 0.04 * t;
    let fade_at = |x: f32| smooth((x + 0.05) / 0.3) * smooth((1.05 - x) / 0.3);

    // Soft bloom underneath the ribbon, so it has body and light, not just strands.
    let n_points = ((w * 1.2) / STEP).ceil() as usize + 1;
    {
        let mut pts = Vec::with_capacity(n_points);
        let mut cols = Vec::with_capacity(n_points);
        let mut widths = Vec::with_capacity(n_points);
        for j in 0..n_points {
            let x = -0.1 + j as f32 * STEP / w;
            pts.push(rect.min + Vec2::new(x * w, center(x) * h));
            let b = p.intensity * ribbon_gain * ribbon_bright * fade_at(x) * 0.16;
            cols.push(glow_color(gradient(p.palette, hue_at(x)), b));
            widths.push(spread(x) * h * 0.9 + 30.0);
        }
        strip(mesh, &pts, &cols, |i| (0.0, widths[i]));
    }

    let mut points = Vec::with_capacity(n_points);
    let mut colors = Vec::with_capacity(n_points);
    let mut feathers = Vec::with_capacity(n_points);

    for i in 0..LINES {
        let s = i as f32 / (LINES - 1) as f32;
        // Edges of the ribbon are brighter, like light catching silk.
        let edge_light = 0.35 + 0.65 * (2.0 * s - 1.0).abs().powf(3.0);
        points.clear();
        colors.clear();
        feathers.clear();
        for j in 0..n_points {
            let x = -0.1 + j as f32 * STEP / w;
            // Twist: rotating the ribbon's cross-section around its middle
            // makes it fold over itself, like a silk band turning in the air.
            let angle = 2.3 * x + 0.21 * t + rf * 1.9;
            let mut y = center(x) + (s - 0.5) * spread(x) * angle.cos();
            y += 0.006 * (7.0 * x + s * TAU + 0.4 * t).sin();
            points.push(rect.min + Vec2::new(x * w, y * h));

            // Fade out at the horizontal ends; a highlight band travels along.
            let band = 0.5 + 0.5 * (3.0 * x - 0.5 * t + rf * 2.0).sin();
            let mut brightness = p.intensity * ribbon_gain * ribbon_bright * fade_at(x) * edge_light
                * (0.35 + 0.65 * band)
                * 0.9;
            // Where the twist turns, the lines bunch up and their sum burns
            // to white: dim each line by its spacing, so a fold is never
            // brighter than an open stretch of ribbon.
            let gap = spread(x) * h * angle.cos().abs() / (LINES - 1) as f32;
            brightness *= (gap / 3.0).clamp(0.12, 1.0);
            colors.push(glow_color(gradient(p.palette, hue_at(x)), brightness));
        }
        // Thin lines: keep ~1px of geometry and dim instead, so they stay smooth.
        let (core, dim) = if line_width < 1.0 { (0.5, line_width) } else { (line_width / 2.0, 1.0) };
        for (c, &pt) in colors.iter_mut().zip(&points) {
            let (b, room) = if p.glass.is_empty() { (0.0, 0.0) } else { blur_at(pt, p.glass) };
            // Behind glass: spread wide and dim, like frosted light.
            *c = c.gamma_multiply(dim * (1.0 - 0.72 * b));
            feathers.push(0.8 + b * room);
        }
        strip(mesh, &points, &colors, |i| (core, feathers[i]));
    }
}

/// Anti-aliased line strip with per-vertex colors, built from 4 vertices per
/// point: transparent feather, solid core, solid core, transparent feather.
/// `size(i)` gives (half core width, feather width) at point i.
fn strip(mesh: &mut Mesh, points: &[Pos2], colors: &[Color32], size: impl Fn(usize) -> (f32, f32)) {
    if points.len() < 2 {
        return;
    }
    let base = mesh.vertices.len() as u32;
    for (i, (&p, &c)) in points.iter().zip(colors).enumerate() {
        let prev = points[i.saturating_sub(1)];
        let next = points[(i + 1).min(points.len() - 1)];
        let normal = (next - prev).normalized().rot90();
        let (core, feather) = size(i);
        mesh.colored_vertex(p - normal * (core + feather), Color32::TRANSPARENT);
        mesh.colored_vertex(p - normal * core, c);
        mesh.colored_vertex(p + normal * core, c);
        mesh.colored_vertex(p + normal * (core + feather), Color32::TRANSPARENT);
    }
    for i in 0..(points.len() as u32 - 1) {
        let a = base + i * 4;
        let b = a + 4;
        for k in 0..3 {
            mesh.add_triangle(a + k, b + k, b + k + 1);
            mesh.add_triangle(a + k, b + k + 1, a + k + 1);
        }
    }
}

/// Darken the corners so the center (where the text is) stays calm.
fn vignette(mesh: &mut Mesh, rect: Rect, bg: Color32) {
    let c = rect.center();
    let base = mesh.vertices.len() as u32;
    let inner = bg.gamma_multiply(0.0);
    let outer = bg.gamma_multiply(0.85);
    let corners = [rect.left_top(), rect.right_top(), rect.right_bottom(), rect.left_bottom()];
    for corner in corners {
        mesh.colored_vertex(c + (corner - c) * 0.45, inner);
    }
    for corner in corners {
        mesh.colored_vertex(corner, outer);
    }
    for i in 0..4 {
        let n = (i + 1) % 4;
        mesh.add_triangle(base + i, base + 4 + i, base + 4 + n);
        mesh.add_triangle(base + i, base + 4 + n, base + n);
    }
}
