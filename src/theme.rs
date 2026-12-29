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

/// Draw the full-window ambient vertical/diagonal gradient driven by the active cover palette.
pub fn paint_ambient_bg(painter: &Painter, rect: Rect, palette: &Palette, time: f64, intensity: f32) {
    let p = palette.primary_c();
    let s = palette.secondary_c();
    let g = palette.glow_c();

    let mut mesh = Mesh::default();
    let tl = Color32::from_rgb(
        ((p.r() as f32) * (0.68 + 0.25 * intensity)).min(255.0) as u8,
        ((p.g() as f32) * (0.68 + 0.25 * intensity)).min(255.0) as u8,
        ((p.b() as f32) * (0.68 + 0.25 * intensity)).min(255.0) as u8,
    );
    let tr = Color32::from_rgb(
        ((g.r() as f32 * 0.32 + s.r() as f32 * 0.68)).min(255.0) as u8,
        ((g.g() as f32 * 0.32 + s.g() as f32 * 0.68)).min(255.0) as u8,
        ((g.b() as f32 * 0.32 + s.b() as f32 * 0.68)).min(255.0) as u8,
    );
    let bl = Color32::from_rgb(
        (s.r() as f32 * 0.65) as u8,
        (s.g() as f32 * 0.65) as u8,
        (s.b() as f32 * 0.65) as u8,
    );
    let br = Color32::from_rgb(
        (s.r() as f32 * 0.55) as u8,
        (s.g() as f32 * 0.55) as u8,
        (s.b() as f32 * 0.55) as u8,
    );

    mesh.colored_vertex(rect.left_top(), tl);
    mesh.colored_vertex(rect.right_top(), tr);
    mesh.colored_vertex(rect.right_bottom(), br);
    mesh.colored_vertex(rect.left_bottom(), bl);
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(0, 2, 3);
    painter.add(mesh);

    // Subtle soft radial glow wash breathing gently.
    let drift_x = (time as f32 * 0.17).sin() * rect.width() * 0.08;
    let drift_y = (time as f32 * 0.13).cos() * rect.height() * 0.06;
    paint_soft_orb(
        painter,
        Pos2::new(rect.center().x + rect.width() * 0.18 + drift_x, rect.center().y - rect.height() * 0.15 + drift_y),
        rect.width().max(rect.height()) * 0.42,
        g,
        (36.0 * intensity).clamp(0.0, 90.0) as u8,
    );
    paint_soft_orb(
        painter,
        Pos2::new(rect.left() + rect.width() * 0.22 - drift_x * 0.7, rect.bottom() - rect.height() * 0.22),
        rect.width().max(rect.height()) * 0.36,
        palette.accent_c(),
        (24.0 * intensity).clamp(0.0, 70.0) as u8,
    );
}

/// Multi-layer translucent radial orb approximating a Gaussian blur with zero shader overhead.
pub fn paint_soft_orb(painter: &Painter, center: Pos2, radius: f32, color: Color32, max_alpha: u8) {
    let steps = 10;
    for i in (1..=steps).rev() {
        let f = i as f32 / steps as f32;
        let r = radius * f;
        let a = ((1.0 - f).powf(1.5) * max_alpha as f32 * 1.4).clamp(0.0, 255.0) as u8;
        if a > 0 {
            painter.circle_filled(center, r, with_alpha(color, a));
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

/// Draw subtle floating ambient particles for Cinema mode.
pub fn paint_particles(painter: &Painter, rect: Rect, color: Color32, time: f64) {
    for i in 0..14 {
        let fi = i as f32;
        let fx = ((fi * 73.13).sin() * 0.5 + 0.5 + (time as f32 * 0.012 * (1.0 + (i % 3) as f32 * 0.3))).fract();
        let fy = ((fi * 19.7).cos() * 0.5 + 0.5 - (time as f32 * 0.015 * (1.0 + (i % 2) as f32 * 0.4))).rem_euclid(1.0);
        let pos = Pos2::new(rect.left() + fx * rect.width(), rect.top() + fy * rect.height());
        let r = 2.0 + (i % 4) as f32 * 1.6;
        paint_soft_orb(painter, pos, r * 4.5, color, 48);
        painter.circle_filled(pos, r, Color32::from_rgba_unmultiplied(255, 255, 255, 110));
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
            paint_soft_orb(&clip, sun_c, sun_r * 2.2, a, 95);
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
            paint_soft_orb(&clip, rect.center(), w * 0.5, a, 55);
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
