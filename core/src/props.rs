// SPDX-FileCopyrightText: 2026 Cat and Mouse contributors
// SPDX-License-Identifier: GPL-2.0-or-later
//! Everything around the cat. Coordinates are canvas units.
use crate::geom::{Map, P2, p2};
use crate::raster::{Color, Painter, Path};
use std::f64::consts::TAU;

// Mid tones that show up on light and dark desktops alike.
const INK: Color = Color::rgb(0x3b2a2a);
const ROSE: Color = Color::rgb(0xf06a86);

fn polar(turns: f64, rx: f64, ry: f64) -> P2 { p2(rx * (TAU * turns).cos(), ry * (TAU * turns).sin()) }
fn placed(size: f64, at: P2) -> Map { Map::NONE.shifted(at).scaled(size, size) }

/// Lettering is drawn by hand: loading a font could stall the compositor.
fn draw_meow(p: &mut Painter, low: P2, high: P2, weight: f64) {
    const M: &[P2] = &[p2(0.0, 1.0), p2(0.12, 0.0), p2(0.45, 0.62), p2(0.78, 0.0), p2(0.9, 1.0)];
    const E: &[P2] = &[p2(0.7, 0.0), p2(0.05, 0.0), p2(0.05, 1.0), p2(0.7, 1.0)];
    const W: &[P2] = &[p2(0.0, 0.0), p2(0.22, 1.0), p2(0.5, 0.35), p2(0.78, 1.0), p2(1.0, 0.0)];
    const TOTAL: f64 = 4.35;
    let unit = (high.x - low.x) / TOTAL;
    for (i, start) in [0.0, 1.2, 2.2, 3.35].into_iter().enumerate() {
        // Every other letter sits a little lower, which looks more like a cat than a typewriter.
        let place = Map { a: unit, b: 0.0, c: 0.0, d: high.y - low.y, e: low.x + start * unit, f: low.y + if i % 2 == 1 { 0.5 } else { -0.5 } };
        let letter = match i {
            0 => Path::polyline(M),
            1 => Path::polyline(E),
            2 => Path::ellipse(p2(0.44, 0.5), 0.44, 0.5),
            _ => Path::polyline(W),
        };
        p.stroke(&letter.mapped(place), weight, INK);
        if i == 1 {
            p.stroke(&Path::polyline(&[p2(0.05, 0.5), p2(0.58, 0.5)]).mapped(place), weight, INK);
        }
    }
}

/// `side` is +1 when the free half of the canvas is the right one, else -1; props are mirrored to match.
pub fn draw_bubble(p: &mut Painter, side: f64, top: f64, loudness: f64) {
    let muted = loudness <= 0.0;
    let size = if muted { p2(19.0, 11.0) } else { p2(30.0 + 26.0 * loudness, 11.0 + 7.0 * loudness) };
    let low = p2(if side > 0.0 { 94.0 - size.x } else { 2.0 }, top);
    let high = low + size;
    let r = size.y * 0.45;
    let root = if side > 0.0 { low.x + 9.0 } else { high.x - 9.0 };
    let tip = p2(root - 2.0 * side, high.y + 4.5);
    // The tail starts 2 above the lower edge, inside the bubble; these are the points where it crosses that edge.
    let crossing = |x: f64| p2(x + (tip.x - x) * 2.0 / 6.5, high.y);
    let mut bubble = Path::at(p2(low.x + r, high.y));
    bubble.line_to(crossing(root - 3.5));
    bubble.line_to(tip);
    bubble.line_to(crossing(root + 3.5));
    bubble.arc_to(p2(high.x - r, high.y - r), r, r, 270.0, 90.0);
    bubble.arc_to(p2(high.x - r, low.y + r), r, r, 0.0, 90.0);
    bubble.arc_to(p2(low.x + r, low.y + r), r, r, 90.0, 90.0);
    bubble.arc_to(p2(low.x + r, high.y - r), r, r, 180.0, 90.0);
    bubble.close();
    p.fill(&bubble, Color::WHITE);
    p.stroke(&bubble, 1.8, INK);
    if muted {
        for i in [-1.0, 0.0, 1.0] {
            p.fill(&Path::ellipse((low + high) / 2.0 + p2(4.5 * i, 0.0), 1.4, 1.4), INK);
        }
    } else {
        let margin = 4.5 + 1.5 * loudness;
        draw_meow(p, low + p2(margin, margin - 1.0), high + p2(-margin, 1.0 - margin), 1.7 + 0.9 * loudness);
    }
}

pub fn draw_spinner(p: &mut Painter, accent: Color, centre: P2, turns: f64) {
    for i in 0..8 {
        let place = f64::from(i) / 8.0;
        let age = (turns - place + 1.0) % 1.0;   // 0 = newest dot
        let r = 2.3 - 0.9 * age;
        p.fill(&Path::ellipse(centre + polar(place - 0.25, 7.5, 7.5), r, r), accent.alpha(1.0 - 0.85 * age));
    }
}

pub fn draw_hearts(p: &mut Painter, from: P2, side: f64, turns: f64) {
    let mut heart = Path::at(p2(0.0, 1.0));
    heart.cubic_to(p2(-1.7, -0.2), p2(-0.8, -1.3), p2(0.0, -0.45));
    heart.cubic_to(p2(0.8, -1.3), p2(1.7, -0.2), p2(0.0, 1.0));
    for i in [0.0, 1.0] {
        let life = (turns + i * 0.5) % 1.0;
        let at = from + p2(side * (5.0 * i + 1.5 * (TAU * life).sin()), -17.0 * life);
        p.fill(&heart.mapped(placed(3.0 + 3.2 * (TAU * life / 2.0).sin(), at)), ROSE.alpha((4.0 * (1.0 - life)).min(1.0)));
    }
}

/// Little arcs left and right of something that trembles. `phase` flips with every frame.
pub fn draw_tremble(p: &mut Painter, centre: P2, half_width: f64, phase: bool) {
    for side in [-1.0, 1.0] {
        for i in [false, true] {
            let n = f64::from(u8::from(i));
            let (x, tall) = (centre.x + side * (half_width + 3.5 * n), 7.0 - 2.0 * n);
            let mut arc = Path::at(p2(x, centre.y - tall));
            arc.quad_to(p2(x + side * 3.0, centre.y), p2(x, centre.y + tall));
            p.stroke(&arc, 1.6, Color::rgb(0x8a8790).alpha(if i == phase { 0.9 } else { 0.45 }));
        }
    }
}

pub fn draw_snores(p: &mut Painter, accent: Color, from: P2, side: f64, turns: f64) {
    for i in [0.0, 0.5] {
        let life = (turns + i) % 1.0;
        let at = from + p2(side * (16.0 * life + 2.0 * (TAU * life).sin()), -26.0 * life);
        let z = Path::polyline(&[p2(-1.0, -1.0), p2(1.0, -1.0), p2(-1.0, 1.0), p2(1.0, 1.0)]);
        p.stroke(&z.mapped(placed(2.0 + 2.6 * life, at)), 1.4 + 1.2 * life, accent.alpha((6.0 * life).min(4.0 * (1.0 - life)).min(1.0)));
    }
}

pub fn draw_stars(p: &mut Painter, accent: Color, centre: P2, side: f64, turns: f64) {
    for i in 0..3 {
        let angle = turns + f64::from(i) / 3.0;
        let size = 3.6 + (TAU * angle).sin();   // nearer stars are larger
        let star: [P2; 10] = std::array::from_fn(|k| {
            centre + polar(angle, 16.0 * side, 5.0) + polar(k as f64 / 10.0 - 0.25, 1.0, 1.0) * if k % 2 == 1 { size * 0.45 } else { size }
        });
        p.fill(&Path::polygon(&star), accent);
    }
}

pub fn draw_whirl(p: &mut Painter, accent: Color, centre: P2, side: f64, turns: f64) {
    for half in [0.0, 0.5] {
        let start = (turns + half) * 360.0;
        let mut arc = Path::default();
        arc.arc_to(centre, 29.0, 9.0, if side > 0.0 { start } else { 180.0 - start }, 75.0 * side);
        p.stroke(&arc, 2.0, accent);
    }
}

pub fn draw_impact(p: &mut Painter, accent: Color, centre: P2, away: P2, gap: f64, strength: f64) {
    let base = away.y.atan2(away.x) / TAU;
    for i in [-1.0, 0.0, 1.0] {
        let inner = centre + polar(base + 0.18 * i, gap, 8.0);
        let outer = centre + polar(base + 0.18 * i, gap + 3.5, 11.5);
        if outer.x >= 2.0 && outer.x <= 94.0 && outer.y >= 2.0 && outer.y <= 94.0 {   // the pointer sits close to the canvas edge
            p.stroke(&Path::polyline(&[inner, outer]), 2.2, accent.alpha(strength));
        }
    }
}
