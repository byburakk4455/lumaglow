use crate::models::{Palette, Track};
use eframe::egui::{self, epaint::Mesh, Color32, Painter, Pos2, Rect, Rounding, Stroke, Vec2};
use std::f32::consts::TAU;

pub fn with_alpha(c: Color32, a: u8) -> Color32 {
    Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), a)
}

pub fn glass_fill(alpha: u8) -> Color32 {
    Color32::from_rgba_unmultiplied(255, 255, 255, alpha)
}

pub fn glass_stroke(alpha: u8) -> Stroke {
    Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(255, 255, 255, alpha))
}

pub fn text_primary() -> Color32 {
    Color32::from_rgb(245, 245, 252)
}

pub fn text_muted() -> Color32 {
    Color32::from_rgba_unmultiplied(220, 220, 240, 155)
}

/// Cached 64x36 GPU texture for silky-smooth, zero-lag ambient gradients.
/// Replaces hundreds of full-screen overlapping triangles with ONE single textured quad per frame.
pub struct AmbientBgCache {
    texture: Option<egui::TextureHandle>,
    last_key: ([u8; 3], [u8; 3], [u8; 3], u8),
}

impl Default for AmbientBgCache {
    fn default() -> Self {
        Self {
            texture: None,
            last_key: ([0; 3], [0; 3], [0; 3], 0),
        }
    }
}

impl AmbientBgCache {
    pub fn paint(&mut self, ctx: &egui::Context, painter: &Painter, rect: Rect, palette: &Palette, intensity: f32) {
        let q = |c: [u8; 3]| [c[0] & 0xFC, c[1] & 0xFC, c[2] & 0xFC];
        let qi = (intensity.clamp(0.0, 1.5) * 20.0) as u8;
        let key = (q(palette.primary), q(palette.secondary), q(palette.glow), qi);

        if self.texture.is_none() || self.last_key != key {
            let w = 64usize;
            let h = 36usize;
            let mut pixels = Vec::with_capacity(w * h);

            let p = palette.primary_c();
            let s = palette.secondary_c();
            let g = palette.glow_c();
            let a = palette.accent_c();
            let k = intensity.clamp(0.0, 1.4);

            for y in 0..h {
                let fy = y as f32 / (h - 1) as f32;
                for x in 0..w {
                    let fx = x as f32 / (w - 1) as f32;

                    // Base smooth diagonal gradient
                    let mut r = p.r() as f32 * (1.0 - fy) * (0.72 + 0.28 * (1.0 - fx))
                        + s.r() as f32 * fy * 0.72;
                    let mut gr = p.g() as f32 * (1.0 - fy) * (0.72 + 0.28 * (1.0 - fx))
                        + s.g() as f32 * fy * 0.72;
                    let mut b = p.b() as f32 * (1.0 - fy) * (0.72 + 0.28 * (1.0 - fx))
                        + s.b() as f32 * fy * 0.72;

                    // Soft upper-right Gaussian glow orb
                    let dx1 = (fx - 0.72) * 1.15;
                    let dy1 = (fy - 0.30) * 1.35;
                    let w1 = (-(dx1 * dx1 + dy1 * dy1) * 3.8).exp() * 0.42 * k;
                    r += g.r() as f32 * w1;
                    gr += g.g() as f32 * w1;
                    b += g.b() as f32 * w1;

                    // Soft lower-left accent wash
                    let dx2 = (fx - 0.20) * 1.2;
                    let dy2 = (fy - 0.78) * 1.4;
                    let w2 = (-(dx2 * dx2 + dy2 * dy2) * 4.2).exp() * 0.26 * k;
                    r += a.r() as f32 * w2;
                    gr += a.g() as f32 * w2;
                    b += a.b() as f32 * w2;

                    pixels.push(Color32::from_rgb(
                        r.clamp(8.0, 255.0) as u8,
                        gr.clamp(8.0, 255.0) as u8,
                        b.clamp(12.0, 255.0) as u8,
                    ));
                }
            }

            let image = egui::ColorImage { size: [w, h], pixels };
            match &mut self.texture {
                Some(tex) => tex.set(image, egui::TextureOptions::LINEAR),
                None => {
                    self.texture = Some(ctx.load_texture(
                        "ambient_bg_tex",
                        image,
                        egui::TextureOptions::LINEAR,
                    ));
                }
            }
            self.last_key = key;
        }

        if let Some(tex) = &self.texture {
            painter.image(
                tex.id(),
                rect,
                Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                Color32::WHITE,
            );
        }
    }
}

/// Fast single-ring radial glow fan (16 triangles instead of 336 — 21x faster!).
pub fn paint_soft_orb(painter: &Painter, center: Pos2, radius: f32, color: Color32, max_alpha: u8) {
    if radius <= 1.0 || max_alpha == 0 {
        return;
    }
    let mut mesh = Mesh::default();
    let segs = 16usize;
    mesh.colored_vertex(center, with_alpha(color, max_alpha));
    let outer = with_alpha(color, 0);
    for i in 0..segs {
        let ang = (i as f32 / segs as f32) * TAU;
        mesh.colored_vertex(
            Pos2::new(center.x + ang.cos() * radius, center.y + ang.sin() * radius),
            outer,
        );
    }
    for i in 0..segs {
        let next = (i + 1) % segs;
        mesh.add_triangle(0, (1 + i) as u32, (1 + next) as u32);
    }
    painter.add(mesh);
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VecIcon {
    Sidebar,
    ChevronLeft,
    ChevronRight,
    Home,
    Search,
    Heart,
    HeartOutline,
    Clock,
    Folder,
    Palette,
    Settings,
    Plus,
    Sparkle,
    Play,
    Pause,
    Prev,
    Next,
    Shuffle,
    Repeat,
    Queue,
    Mic,
    Volume,
    Close,
}

/// Draw crisp vector icons with `egui::Painter` so no OS/font glyphs turn into `□` boxes.
pub fn paint_icon(painter: &Painter, icon: VecIcon, center: Pos2, size: f32, color: Color32) {
    let r = size * 0.42;
    let sw = (size * 0.105).clamp(1.3, 2.2);
    let st = Stroke::new(sw, color);

    match icon {
        VecIcon::Sidebar => {
            let rect = Rect::from_center_size(center, Vec2::new(r * 2.0, r * 1.65));
            painter.rect_stroke(rect, Rounding::same(2.2), st);
            let sx = rect.left() + rect.width() * 0.36;
            painter.line_segment([Pos2::new(sx, rect.top()), Pos2::new(sx, rect.bottom())], st);
        }
        VecIcon::ChevronLeft => {
            painter.line_segment(
                [Pos2::new(center.x + r * 0.35, center.y - r * 0.72), Pos2::new(center.x - r * 0.38, center.y)],
                st,
            );
            painter.line_segment(
                [Pos2::new(center.x - r * 0.38, center.y), Pos2::new(center.x + r * 0.35, center.y + r * 0.72)],
                st,
            );
        }
        VecIcon::ChevronRight => {
            painter.line_segment(
                [Pos2::new(center.x - r * 0.35, center.y - r * 0.72), Pos2::new(center.x + r * 0.38, center.y)],
                st,
            );
            painter.line_segment(
                [Pos2::new(center.x + r * 0.38, center.y), Pos2::new(center.x - r * 0.35, center.y + r * 0.72)],
                st,
            );
        }
        VecIcon::Home => {
            let top = Pos2::new(center.x, center.y - r * 0.85);
            let left = Pos2::new(center.x - r * 0.88, center.y - r * 0.02);
            let right = Pos2::new(center.x + r * 0.88, center.y - r * 0.02);
            painter.line_segment([left, top], st);
            painter.line_segment([top, right], st);
            let body = Rect::from_min_max(
                Pos2::new(center.x - r * 0.62, center.y - r * 0.05),
                Pos2::new(center.x + r * 0.62, center.y + r * 0.78),
            );
            painter.line_segment([body.left_top(), body.left_bottom()], st);
            painter.line_segment([body.right_top(), body.right_bottom()], st);
            painter.line_segment([body.left_bottom(), body.right_bottom()], st);
        }
        VecIcon::Search => {
            let c = Pos2::new(center.x - r * 0.16, center.y - r * 0.16);
            painter.circle_stroke(c, r * 0.60, st);
            painter.line_segment(
                [Pos2::new(c.x + r * 0.42, c.y + r * 0.42), Pos2::new(center.x + r * 0.84, center.y + r * 0.84)],
                st,
            );
        }
        VecIcon::Heart => {
            let lobe_r = r * 0.44;
            let lc = Pos2::new(center.x - lobe_r * 0.88, center.y - r * 0.22);
            let rc = Pos2::new(center.x + lobe_r * 0.88, center.y - r * 0.22);
            painter.circle_filled(lc, lobe_r, color);
            painter.circle_filled(rc, lobe_r, color);
            let tri = vec![
                Pos2::new(lc.x - lobe_r * 0.90, lc.y + lobe_r * 0.36),
                Pos2::new(rc.x + lobe_r * 0.90, rc.y + lobe_r * 0.36),
                Pos2::new(center.x, center.y + r * 0.82),
            ];
            painter.add(egui::Shape::convex_polygon(tri, color, Stroke::NONE));
        }
        VecIcon::HeartOutline => {
            let pts: Vec<Pos2> = (0..32)
                .map(|i| {
                    let t = (i as f32 / 32.0) * TAU;
                    let x = 16.0 * t.sin().powi(3);
                    let y = -(13.0 * t.cos() - 5.0 * (2.0 * t).cos() - 2.0 * (3.0 * t).cos() - (4.0 * t).cos());
                    Pos2::new(center.x + x * (r / 17.5), center.y + y * (r / 17.5) + r * 0.08)
                })
                .collect();
            painter.add(egui::Shape::closed_line(pts, st));
        }
        VecIcon::Clock => {
            painter.circle_stroke(center, r * 0.82, st);
            painter.line_segment([center, Pos2::new(center.x, center.y - r * 0.45)], st);
            painter.line_segment([center, Pos2::new(center.x + r * 0.36, center.y + r * 0.16)], st);
        }
        VecIcon::Folder => {
            let body = Rect::from_min_max(
                Pos2::new(center.x - r * 0.86, center.y - r * 0.36),
                Pos2::new(center.x + r * 0.86, center.y + r * 0.68),
            );
            let tab = Rect::from_min_max(
                Pos2::new(center.x - r * 0.86, center.y - r * 0.66),
                Pos2::new(center.x - r * 0.10, center.y - r * 0.25),
            );
            painter.rect_stroke(tab, Rounding::same(1.5), st);
            painter.rect_stroke(body, Rounding::same(2.0), st);
        }
        VecIcon::Palette => {
            painter.circle_stroke(center, r * 0.82, st);
            for (dx, dy) in [(-0.34, -0.22), (0.04, -0.38), (0.36, -0.10), (-0.10, 0.30)] {
                painter.circle_filled(Pos2::new(center.x + r * dx, center.y + r * dy), r * 0.14, color);
            }
        }
        VecIcon::Settings => {
            painter.circle_stroke(center, r * 0.42, st);
            for i in 0..8 {
                let a = (i as f32 / 8.0) * TAU;
                let p0 = Pos2::new(center.x + a.cos() * r * 0.56, center.y + a.sin() * r * 0.56);
                let p1 = Pos2::new(center.x + a.cos() * r * 0.88, center.y + a.sin() * r * 0.88);
                painter.line_segment([p0, p1], Stroke::new(sw * 1.15, color));
            }
        }
        VecIcon::Plus => {
            painter.line_segment([Pos2::new(center.x - r * 0.68, center.y), Pos2::new(center.x + r * 0.68, center.y)], st);
            painter.line_segment([Pos2::new(center.x, center.y - r * 0.68), Pos2::new(center.x, center.y + r * 0.68)], st);
        }
        VecIcon::Sparkle => {
            let k = r * 0.26;
            let pts = vec![
                Pos2::new(center.x, center.y - r * 0.90),
                Pos2::new(center.x + k, center.y - k),
                Pos2::new(center.x + r * 0.90, center.y),
                Pos2::new(center.x + k, center.y + k),
                Pos2::new(center.x, center.y + r * 0.90),
                Pos2::new(center.x - k, center.y + k),
                Pos2::new(center.x - r * 0.90, center.y),
                Pos2::new(center.x - k, center.y - k),
            ];
            painter.add(egui::Shape::closed_line(pts, st));
        }
        VecIcon::Play => {
            let pts = vec![
                Pos2::new(center.x - r * 0.42, center.y - r * 0.68),
                Pos2::new(center.x + r * 0.68, center.y),
                Pos2::new(center.x - r * 0.42, center.y + r * 0.68),
            ];
            painter.add(egui::Shape::convex_polygon(pts, color, Stroke::NONE));
        }
        VecIcon::Pause => {
            let bw = r * 0.34;
            let bh = r * 1.24;
            let gap = r * 0.26;
            painter.rect_filled(
                Rect::from_center_size(Pos2::new(center.x - gap - bw * 0.5, center.y), Vec2::new(bw, bh)),
                Rounding::same(bw * 0.45),
                color,
            );
            painter.rect_filled(
                Rect::from_center_size(Pos2::new(center.x + gap + bw * 0.5, center.y), Vec2::new(bw, bh)),
                Rounding::same(bw * 0.45),
                color,
            );
        }
        VecIcon::Prev => {
            let bar_x = center.x - r * 0.62;
            painter.line_segment([Pos2::new(bar_x, center.y - r * 0.62), Pos2::new(bar_x, center.y + r * 0.62)], Stroke::new(sw * 1.1, color));
            let pts = vec![
                Pos2::new(center.x + r * 0.60, center.y - r * 0.60),
                Pos2::new(center.x - r * 0.46, center.y),
                Pos2::new(center.x + r * 0.60, center.y + r * 0.60),
            ];
            painter.add(egui::Shape::convex_polygon(pts, color, Stroke::NONE));
        }
        VecIcon::Next => {
            let bar_x = center.x + r * 0.62;
            painter.line_segment([Pos2::new(bar_x, center.y - r * 0.62), Pos2::new(bar_x, center.y + r * 0.62)], Stroke::new(sw * 1.1, color));
            let pts = vec![
                Pos2::new(center.x - r * 0.60, center.y - r * 0.60),
                Pos2::new(center.x + r * 0.46, center.y),
                Pos2::new(center.x - r * 0.60, center.y + r * 0.60),
            ];
            painter.add(egui::Shape::convex_polygon(pts, color, Stroke::NONE));
        }
        VecIcon::Shuffle => {
            // Crossing paths
            painter.line_segment([Pos2::new(center.x - r * 0.78, center.y + r * 0.42), Pos2::new(center.x + r * 0.68, center.y - r * 0.42)], st);
            painter.line_segment([Pos2::new(center.x - r * 0.78, center.y - r * 0.42), Pos2::new(center.x - r * 0.14, center.y - r * 0.08)], st);
            painter.line_segment([Pos2::new(center.x + r * 0.14, center.y + r * 0.08), Pos2::new(center.x + r * 0.68, center.y + r * 0.42)], st);
            // Upper arrowhead
            painter.line_segment([Pos2::new(center.x + r * 0.42, center.y - r * 0.66), Pos2::new(center.x + r * 0.74, center.y - r * 0.42)], st);
            painter.line_segment([Pos2::new(center.x + r * 0.42, center.y - r * 0.18), Pos2::new(center.x + r * 0.74, center.y - r * 0.42)], st);
            // Lower arrowhead
            painter.line_segment([Pos2::new(center.x + r * 0.42, center.y + r * 0.18), Pos2::new(center.x + r * 0.74, center.y + r * 0.42)], st);
            painter.line_segment([Pos2::new(center.x + r * 0.42, center.y + r * 0.66), Pos2::new(center.x + r * 0.74, center.y + r * 0.42)], st);
        }
        VecIcon::Repeat => {
            let rr = Rect::from_center_size(center, Vec2::new(r * 1.48, r * 1.02));
            painter.rect_stroke(rr, Rounding::same(r * 0.36), st);
            // Top-right arrowhead
            painter.line_segment([Pos2::new(rr.left() + r * 0.30, rr.top() - r * 0.24), Pos2::new(rr.left() + r * 0.60, rr.top())], st);
            painter.line_segment([Pos2::new(rr.left() + r * 0.30, rr.top() + r * 0.24), Pos2::new(rr.left() + r * 0.60, rr.top())], st);
        }
        VecIcon::Queue => {
            for dy in [-0.46, 0.0, 0.46] {
                painter.line_segment(
                    [Pos2::new(center.x - r * 0.74, center.y + r * dy), Pos2::new(center.x + r * 0.74, center.y + r * dy)],
                    st,
                );
            }
        }
        VecIcon::Mic => {
            let cap = Rect::from_center_size(Pos2::new(center.x, center.y - r * 0.22), Vec2::new(r * 0.68, r * 1.05));
            painter.rect_stroke(cap, Rounding::same(r * 0.34), st);
            painter.line_segment([Pos2::new(center.x, center.y + r * 0.48), Pos2::new(center.x, center.y + r * 0.82)], st);
            painter.line_segment([Pos2::new(center.x - r * 0.38, center.y + r * 0.82), Pos2::new(center.x + r * 0.38, center.y + r * 0.82)], st);
        }
        VecIcon::Volume => {
            let body = vec![
                Pos2::new(center.x - r * 0.72, center.y - r * 0.28),
                Pos2::new(center.x - r * 0.32, center.y - r * 0.28),
                Pos2::new(center.x + r * 0.10, center.y - r * 0.66),
                Pos2::new(center.x + r * 0.10, center.y + r * 0.66),
                Pos2::new(center.x - r * 0.32, center.y + r * 0.28),
                Pos2::new(center.x - r * 0.72, center.y + r * 0.28),
            ];
            painter.add(egui::Shape::convex_polygon(body, color, Stroke::NONE));
            painter.line_segment([Pos2::new(center.x + r * 0.38, center.y - r * 0.26), Pos2::new(center.x + r * 0.38, center.y + r * 0.26)], st);
            painter.line_segment([Pos2::new(center.x + r * 0.68, center.y - r * 0.48), Pos2::new(center.x + r * 0.68, center.y + r * 0.48)], st);
        }
        VecIcon::Close => {
            painter.line_segment([Pos2::new(center.x - r * 0.58, center.y - r * 0.58), Pos2::new(center.x + r * 0.58, center.y + r * 0.58)], st);
            painter.line_segment([Pos2::new(center.x + r * 0.58, center.y - r * 0.58), Pos2::new(center.x - r * 0.58, center.y + r * 0.58)], st);
        }
    }
}

/// Draw floating glossy bubbles / ambient spheres for the "Ambient Orbs" player look.
pub fn paint_ambient_bubbles(painter: &Painter, rect: Rect, palette: &Palette, time: f64, is_playing: bool) {
    let speed = if is_playing { 0.45 } else { 0.1 };
    let t = time as f32 * speed;
    let orbs = [
        (0.70, 0.18, 128.0, 0.0),
        (0.92, 0.56, 115.0, 1.9),
        (0.68, 0.72, 74.0, 3.4),
        (0.28, 0.22, 62.0, 4.7),
    ];
    for (fx, fy, rad, phase) in orbs {
        let cx = rect.left() + rect.width() * fx + (t + phase).sin() * 18.0;
        let cy = rect.top() + rect.height() * fy + (t * 0.8 + phase).cos() * 14.0;
        let c = Pos2::new(cx, cy);
        paint_soft_orb(painter, c, rad * 1.25, palette.glow_c(), 28);
        painter.circle_filled(c, rad, with_alpha(palette.accent_c(), 34));
        painter.circle_stroke(c, rad, Stroke::new(1.5_f32, Color32::from_rgba_unmultiplied(255, 255, 255, 58)));
        // Top-left specular arc dot.
        painter.circle_filled(
            Pos2::new(cx - rad * 0.34, cy - rad * 0.34),
            rad * 0.22,
            Color32::from_rgba_unmultiplied(255, 255, 255, 28),
        );
    }
}

/// Draw subtle lightweight floating ambient particles for Cinema mode.
pub fn paint_particles(painter: &Painter, rect: Rect, color: Color32, time: f64) {
    for i in 0..10 {
        let fi = i as f32;
        let fx = ((fi * 73.13).sin() * 0.5 + 0.5 + (time as f32 * 0.010 * (1.0 + (i % 3) as f32 * 0.3))).fract();
        let fy = ((fi * 19.7).cos() * 0.5 + 0.5 - (time as f32 * 0.012 * (1.0 + (i % 2) as f32 * 0.4))).rem_euclid(1.0);
        let pos = Pos2::new(rect.left() + fx * rect.width(), rect.top() + fy * rect.height());
        let r = 2.0 + (i % 4) as f32 * 1.4;
        painter.circle_filled(pos, r * 3.0, with_alpha(color, 26));
        painter.circle_filled(pos, r, Color32::from_rgba_unmultiplied(255, 255, 255, 95));
    }
}

/// Paint procedural stylized cover art matching Overglow's aesthetic for each track.
pub fn paint_cover_art(painter: &Painter, rect: Rect, track: &Track, rounding: f32) {
    let p = track.palette.primary_c();
    let s = track.palette.secondary_c();
    let a = track.palette.accent_c();
    let g = track.palette.glow_c();

    let clip = painter.with_clip_rect(rect);
    let r = Rounding::same(rounding);

    // Base fill
    clip.rect_filled(rect, r, s);

    // Gradient sky / backdrop
    let mut mesh = Mesh::default();
    mesh.colored_vertex(rect.left_top(), p);
    mesh.colored_vertex(rect.right_top(), with_alpha(g, 210));
    mesh.colored_vertex(rect.right_bottom(), s);
    mesh.colored_vertex(rect.left_bottom(), with_alpha(a, 120));
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(0, 2, 3);
    clip.add(mesh);

    let w = rect.width();
    let h = rect.height();
    let style = hash_str(&track.id) % 4;

    match style {
        0 => {
            // Sunset horizon over water (like "Long Way Down to Water")
            let horizon = rect.top() + h * 0.56;
            let sun_r = w.min(h) * 0.18;
            let sun_c = Pos2::new(rect.center().x, horizon - sun_r * 0.85);
            clip.circle_filled(sun_c, sun_r * 1.55, with_alpha(a, 52));
            clip.circle_filled(sun_c, sun_r, Color32::from_rgb(255, 232, 198));
            clip.rect_filled(
                Rect::from_min_max(Pos2::new(rect.left(), horizon), rect.right_bottom()),
                Rounding { nw: 0.0, ne: 0.0, sw: rounding, se: rounding },
                Color32::from_rgba_unmultiplied(12, 22, 42, 235),
            );
            for i in 0..10 {
                let fy = horizon + 4.0 + i as f32 * (h * 0.42 / 10.0);
                let rw = sun_r * (1.7 - i as f32 * 0.12).max(0.3);
                clip.line_segment(
                    [Pos2::new(rect.center().x - rw, fy), Pos2::new(rect.center().x + rw, fy)],
                    Stroke::new((h * 0.015).max(1.0), Color32::from_rgba_unmultiplied(240, 214, 188, 175)),
                );
            }
        }
        1 => {
            // Bokeh city lights (like "Deck Lights")
            let dark_base = Rect::from_min_max(Pos2::new(rect.left(), rect.top() + h * 0.58), rect.right_bottom());
            clip.rect_filled(
                dark_base,
                Rounding { nw: 0.0, ne: 0.0, sw: rounding, se: rounding },
                Color32::from_rgba_unmultiplied(6, 12, 18, 190),
            );
            let seed = hash_str(&track.title);
            for i in 0..12 {
                let fi = (seed + i * 31) as f32;
                let bx = rect.left() + ((fi * 17.3).sin() * 0.5 + 0.5) * w * 0.8 + w * 0.1;
                let by = rect.top() + ((fi * 9.7).cos() * 0.5 + 0.5) * h * 0.48 + h * 0.08;
                let br = (w.min(h) * (0.045 + (i % 3) as f32 * 0.025)).max(2.0);
                let col = if i % 2 == 0 { a } else { Color32::from_rgb(245, 200, 148) };
                clip.circle_filled(Pos2::new(bx, by), br, with_alpha(col, 145));
                clip.circle_stroke(Pos2::new(bx, by), br, Stroke::new(0.8_f32, with_alpha(Color32::WHITE, 55)));
            }
        }
        2 => {
            // Vertical audio spectrum bars (like "Lift" / "Violet Towers")
            let bars = 11usize;
            let gap = w * 0.028;
            let bar_w = (w * 0.72 - gap * (bars - 1) as f32) / bars as f32;
            let start_x = rect.center().x - (bar_w * bars as f32 + gap * (bars - 1) as f32) * 0.5;
            for i in 0..bars {
                let dist = ((i as f32 - (bars - 1) as f32 * 0.5) / (bars as f32 * 0.5)).abs();
                let bh = h * (0.58 - dist * 0.34).max(0.14);
                let x = start_x + i as f32 * (bar_w + gap);
                let bar_rect = Rect::from_min_max(
                    Pos2::new(x, rect.bottom() - bh),
                    Pos2::new(x + bar_w, rect.bottom()),
                );
                clip.rect_filled(bar_rect, Rounding::same(bar_w * 0.45), Color32::from_rgba_unmultiplied(245, 238, 255, 190));
            }
        }
        _ => {
            // Mosaic prism crystals (like "Glass Arcade")
            let cols = 5usize;
            let rows = 5usize;
            let cw = w / cols as f32;
            let ch = h / rows as f32;
            let seed = hash_str(&track.album);
            for r_i in 0..rows {
                for c_i in 0..cols {
                    let k = (seed.wrapping_add((r_i * 7 + c_i * 13) as u32)) % 5;
                    let col = match k {
                        0 => a,
                        1 => g,
                        2 => p,
                        3 => Color32::from_rgb(248, 128, 196),
                        _ => Color32::from_rgb(92, 224, 245),
                    };
                    let cell = Rect::from_min_size(
                        Pos2::new(rect.left() + c_i as f32 * cw, rect.top() + r_i as f32 * ch),
                        Vec2::new(cw + 0.5, ch + 0.5),
                    );
                    clip.rect_filled(cell, Rounding::ZERO, with_alpha(col, 155));
                }
            }
            clip.circle_filled(rect.center(), w * 0.42, with_alpha(a, 34));
        }
    }

    // Subtle crisp glass border around cover
    painter.rect_stroke(rect, r, Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(255, 255, 255, 36)));
}

/// Draw Overglow's signature audio-reactive glowing organic ring!
pub fn paint_glow_ring(
    painter: &Painter,
    center: Pos2,
    radius: f32,
    palette: &Palette,
    time: f64,
    is_playing: bool,
    inner_track: Option<&Track>,
) {
    let t = time as f32 * if is_playing { 2.4 } else { 0.45 };
    let pulse = if is_playing { 1.0 + (t * 1.8).sin() * 0.045 } else { 1.0 };

    // Soft outer halo
    paint_soft_orb(painter, center, radius * 1.55 * pulse, palette.glow_c(), 95);

    // Organic oscillating ring points
    let segs = 48usize;
    let mut outer_pts = Vec::with_capacity(segs);
    for i in 0..segs {
        let ang = (i as f32 / segs as f32) * TAU;
        let wobble = if is_playing {
            (ang * 3.0 + t).sin() * radius * 0.055 + (ang * 5.0 - t * 1.4).cos() * radius * 0.03
        } else {
            (ang * 3.0 + t).sin() * radius * 0.025
        };
        let rr = radius * pulse + wobble;
        outer_pts.push(Pos2::new(center.x + ang.cos() * rr, center.y + ang.sin() * rr));
    }

    let mut ring_mesh = egui::Shape::closed_line(
        outer_pts.clone(),
        Stroke::new((radius * 0.17).max(2.4), palette.accent_c()),
    );
    painter.add(ring_mesh);

    // Bright thin core stroke
    ring_mesh = egui::Shape::closed_line(
        outer_pts,
        Stroke::new((radius * 0.06).max(1.2), Color32::from_rgba_unmultiplied(245, 248, 255, 225)),
    );
    painter.add(ring_mesh);

    if let Some(track) = inner_track {
        let inner_r = radius * 0.72;
        let cover_rect = Rect::from_center_size(center, Vec2::splat(inner_r * 2.0));
        paint_cover_art(painter, cover_rect, track, inner_r);
    } else {
        painter.circle_filled(center, radius * 0.74, with_alpha(palette.secondary_c(), 220));
    }
}

/// Draw the spinning vinyl record + animated tonearm for the "Vinyl Turntable" look.
pub fn paint_vinyl_turntable(
    painter: &Painter,
    center: Pos2,
    radius: f32,
    track: &Track,
    time: f64,
    is_playing: bool,
) {
    let angle = if is_playing { (time as f32) * 1.15 } else { 0.35 };

    // Soft ambient shadow
    paint_soft_orb(painter, center + Vec2::new(0.0, 6.0), radius * 1.18, Color32::BLACK, 120);
    // Outer black vinyl disc
    painter.circle_filled(center, radius, Color32::from_rgb(16, 16, 20));
    painter.circle_stroke(center, radius, Stroke::new(1.5_f32, Color32::from_rgba_unmultiplied(255, 255, 255, 38)));

    // Subtle concentric grooves
    for i in 1..14 {
        let gr = radius * (0.42 + i as f32 * 0.042);
        painter.circle_stroke(
            center,
            gr,
            Stroke::new(0.9_f32, Color32::from_rgba_unmultiplied(255, 255, 255, if i % 3 == 0 { 18 } else { 9 })),
        );
    }

    // Specular sheen arcs rotating subtly
    for k in [0.0_f32, std::f32::consts::PI] {
        let a0 = k + 0.65;
        let pts: Vec<Pos2> = (0..10)
            .map(|i| {
                let a = a0 + i as f32 * 0.06;
                Pos2::new(center.x + a.cos() * radius * 0.72, center.y + a.sin() * radius * 0.72)
            })
            .collect();
        painter.add(egui::Shape::line(
            pts,
            Stroke::new(radius * 0.14, Color32::from_rgba_unmultiplied(255, 255, 255, 10)),
        ));
    }

    // Center album cover label
    let label_r = radius * 0.39;
    let label_rect = Rect::from_center_size(center, Vec2::splat(label_r * 2.0));
    paint_cover_art(painter, label_rect, track, label_r);

    // Spinning marker dot on label so rotation is visibly alive
    let dot_pos = Pos2::new(
        center.x + angle.cos() * label_r * 0.72,
        center.y + angle.sin() * label_r * 0.72,
    );
    painter.circle_filled(dot_pos, 3.0, Color32::from_rgba_unmultiplied(255, 255, 255, 190));

    // Spindle hole
    painter.circle_filled(center, 5.0, Color32::from_rgb(20, 20, 26));
    painter.circle_stroke(center, 5.0, Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(255, 255, 255, 80)));

    // Tonearm on the right
    let pivot = Pos2::new(center.x + radius * 1.04, center.y - radius * 0.78);
    let arm_tip = if is_playing {
        Pos2::new(center.x + radius * 0.72, center.y + radius * 0.30)
    } else {
        Pos2::new(center.x + radius * 1.08, center.y + radius * 0.38)
    };
    painter.line_segment([pivot, arm_tip], Stroke::new(4.5_f32, Color32::from_rgb(232, 232, 240)));
    painter.circle_filled(arm_tip, 4.5, Color32::from_rgb(250, 250, 255));
    painter.circle_filled(pivot, 14.0, Color32::from_rgb(44, 42, 54));
    painter.circle_stroke(pivot, 14.0, Stroke::new(1.5_f32, Color32::from_rgba_unmultiplied(255, 255, 255, 90)));
    painter.circle_filled(pivot, 6.0, Color32::from_rgb(218, 218, 228));
}

pub fn format_time(secs: f32) -> String {
    let total = secs.max(0.0) as u32;
    format!("{}:{:02}", total / 60, total % 60)
}

fn hash_str(s: &str) -> u32 {
    let mut h: u32 = 2166136261;
    for b in s.bytes() {
        h ^= b as u32;
        h = h.wrapping_mul(16777619);
    }
    h
}

/// Custom thin pill slider matching Overglow's seek & volume bars.
pub fn thin_slider(ui: &mut egui::Ui, value: &mut f32, range: std::ops::RangeInclusive<f32>, width: f32, accent: Color32) -> bool {
    let height = 14.0;
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(width, height), egui::Sense::click_and_drag());
    let mut changed = false;
    if resp.dragged() || resp.clicked() {
        if let Some(pos) = resp.interact_pointer_pos() {
            let t = ((pos.x - rect.left()) / rect.width()).clamp(0.0, 1.0);
            *value = *range.start() + (*range.end() - *range.start()) * t;
            changed = true;
        }
    }
    let norm = ((*value - *range.start()) / (*range.end() - *range.start()).max(0.0001)).clamp(0.0, 1.0);
    let cy = rect.center().y;
    let track_h = 3.5;
    let track_rect = Rect::from_min_max(
        Pos2::new(rect.left(), cy - track_h * 0.5),
        Pos2::new(rect.right(), cy + track_h * 0.5),
    );
    ui.painter().rect_filled(track_rect, Rounding::same(2.0), Color32::from_rgba_unmultiplied(255, 255, 255, 65));

    let fill_x = rect.left() + rect.width() * norm;
    let fill_rect = Rect::from_min_max(track_rect.left_top(), Pos2::new(fill_x, track_rect.bottom()));
    ui.painter().rect_filled(fill_rect, Rounding::same(2.0), accent);

    let thumb_r = if resp.hovered() || resp.dragged() { 6.0 } else { 4.8 };
    ui.painter().circle_filled(Pos2::new(fill_x, cy), thumb_r, Color32::WHITE);
    changed
}
