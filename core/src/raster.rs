// SPDX-FileCopyrightText: 2026 Cat and Mouse contributors
// SPDX-License-Identifier: GPL-2.0-or-later
//! A small anti-aliasing painter for premultiplied 0xAARRGGBB images. Like Qt's it measures the exact area that a shape
//! covers of each pixel, so edges look the same. It knows only what the cat needs: solid colours, round pens, uniform
//! scaling. Everything is safe Rust: a wrong coordinate can at worst panic, never write outside the image.
use crate::geom::{Map, P2, p2};

const TOLERANCE: f64 = 0.05; // px between a curve and the polygon that replaces it

#[derive(Clone, Copy)]
enum Command { Move(P2), Line(P2), Quad(P2, P2), Cubic(P2, P2, P2), Close }

#[derive(Clone, Default)]
pub struct Path { commands: Vec<Command> }

impl Path {
    pub fn at(start: P2) -> Path { Path { commands: vec![Command::Move(start)] } }
    pub fn line_to(&mut self, p: P2) { self.commands.push(Command::Line(p)); }
    pub fn quad_to(&mut self, c: P2, p: P2) { self.commands.push(Command::Quad(c, p)); }
    pub fn cubic_to(&mut self, c: P2, d: P2, p: P2) { self.commands.push(Command::Cubic(c, d, p)); }
    pub fn close(&mut self) { self.commands.push(Command::Close); }

    pub fn polyline(points: &[P2]) -> Path {
        let mut path = Path::default();
        path.commands.extend(points.iter().enumerate().map(|(i, &p)| if i == 0 { Command::Move(p) } else { Command::Line(p) }));
        path
    }
    pub fn polygon(points: &[P2]) -> Path {
        let mut path = Path::polyline(points);
        path.close();
        path
    }
    /// The unit circle, mapped.
    pub fn circle(map: Map) -> Path {
        const K: f64 = 0.552_284_749_8;
        let at = |x, y| map.of(p2(x, y));
        let mut path = Path::at(at(1.0, 0.0));
        path.cubic_to(at(1.0, K), at(K, 1.0), at(0.0, 1.0));
        path.cubic_to(at(-K, 1.0), at(-1.0, K), at(-1.0, 0.0));
        path.cubic_to(at(-1.0, -K), at(-K, -1.0), at(0.0, -1.0));
        path.cubic_to(at(K, -1.0), at(1.0, -K), at(1.0, 0.0));
        path.close();
        path
    }
    pub fn ellipse(centre: P2, rx: f64, ry: f64) -> Path { Path::circle(Map { a: rx, b: 0.0, c: 0.0, d: ry, e: centre.x, f: centre.y }) }
    /// Continues along an ellipse; angles in degrees, counterclockwise from the right as seen on the screen.
    pub fn arc_to(&mut self, centre: P2, rx: f64, ry: f64, start: f64, sweep: f64) {
        let parts = (sweep.abs() / 90.0).ceil().max(1.0) as i32;
        let step = (sweep / f64::from(parts)).to_radians();
        let k = 4.0 / 3.0 * (step / 4.0).tan();
        for i in 0..parts {
            let (s0, c0) = (start.to_radians() + f64::from(i) * step).sin_cos();
            let (s1, c1) = (start.to_radians() + f64::from(i + 1) * step).sin_cos();
            let at = |x: f64, y: f64| p2(centre.x + rx * x, centre.y - ry * y);
            if self.commands.is_empty() {
                self.commands.push(Command::Move(at(c0, s0)));
            } else if i == 0 {
                self.line_to(at(c0, s0));
            }
            self.cubic_to(at(c0 - k * s0, s0 + k * c0), at(c1 + k * s1, s1 - k * c1), at(c1, s1));
        }
    }
    pub fn mapped(&self, map: Map) -> Path {
        Path {
            commands: self.commands.iter().map(|&c| match c {
                Command::Move(p) => Command::Move(map.of(p)),
                Command::Line(p) => Command::Line(map.of(p)),
                Command::Quad(c, p) => Command::Quad(map.of(c), map.of(p)),
                Command::Cubic(c, d, p) => Command::Cubic(map.of(c), map.of(d), map.of(p)),
                Command::Close => Command::Close,
            }).collect(),
        }
    }

    /// Calls `each` with every subpath as a chain of short lines in pixels, and whether it is closed.
    fn flatten(&self, map: Map, line: &mut Vec<P2>, mut each: impl FnMut(&[P2], bool)) {
        line.clear();
        let mut last = P2::ZERO;
        for &command in &self.commands {
            match command {
                Command::Move(p) => {
                    if line.len() > 1 {
                        each(line, false);
                    }
                    line.clear();
                    last = map.of(p);
                    line.push(last);
                }
                Command::Line(p) => {
                    last = map.of(p);
                    push(line, last);
                }
                Command::Quad(c, p) => {
                    let (a, c, p) = (last, map.of(c), map.of(p));
                    let bend = size(a - c * 2.0 + p);
                    let parts = (bend / (4.0 * TOLERANCE)).sqrt().ceil().clamp(1.0, 100.0) as i32;
                    for i in 1..parts {
                        let t = f64::from(i) / f64::from(parts);
                        push(line, a * ((1.0 - t) * (1.0 - t)) + c * (2.0 * t * (1.0 - t)) + p * (t * t));
                    }
                    push(line, p);
                    last = p;
                }
                Command::Cubic(c, d, p) => {
                    let (a, c, d, p) = (last, map.of(c), map.of(d), map.of(p));
                    let bend = size(a - c * 2.0 + d).max(size(c - d * 2.0 + p));
                    let parts = (0.75 * bend / TOLERANCE).sqrt().ceil().clamp(1.0, 100.0) as i32;
                    for i in 1..parts {
                        let t = f64::from(i) / f64::from(parts);
                        let u = 1.0 - t;
                        push(line, a * (u * u * u) + c * (3.0 * u * u * t) + d * (3.0 * u * t * t) + p * (t * t * t));
                    }
                    push(line, p);
                    last = p;
                }
                Command::Close => {
                    if line.len() > 1 && (line[0] - line[line.len() - 1]).length() < 1e-3 {
                        line.pop();
                    }
                    if line.len() > 1 {
                        each(line, true);
                    }
                    let start = line.first().copied().unwrap_or(last);
                    line.clear();
                    line.push(start);
                    last = start;
                }
            }
        }
        if line.len() > 1 {
            each(line, false);
        }
    }

    /// Smallest box around the curves, as (top left, bottom right).
    pub fn bounds(&self) -> (P2, P2) {
        let (mut low, mut high) = (p2(f64::MAX, f64::MAX), p2(f64::MIN, f64::MIN));
        // Measured on an enlarged polygon, which is precise enough and needs no calculus.
        self.flatten(Map::NONE.scaled(8.0, 8.0), &mut Vec::new(), |line, _| {
            for p in line {
                low = p2(low.x.min(p.x), low.y.min(p.y));
                high = p2(high.x.max(p.x), high.y.max(p.y));
            }
        });
        (low / 8.0, high / 8.0)
    }
}

/// Like P2::length, but without the precautions for huge numbers.
fn size(v: P2) -> f64 { v.dot(v).sqrt() }
/// Rounds up. Ordinary x86-64 has no instruction for that, and calling a function for every row would be slow.
fn up(v: f32) -> usize {
    let whole = v as i32;
    (whole + i32::from((whole as f32) < v)) as usize
}

fn push(line: &mut Vec<P2>, p: P2) {
    if line.last().is_none_or(|&l| (p.x - l.x).abs() + (p.y - l.y).abs() > 1e-3) {
        line.push(p);
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Color { pub r: f32, pub g: f32, pub b: f32, pub a: f32 }

impl Color {
    pub const WHITE: Color = Color::rgb(0xffffff);
    pub const BLACK: Color = Color::rgb(0);
    pub const fn rgb(v: u32) -> Color {
        Color { r: ((v >> 16) & 255) as f32 / 255.0, g: ((v >> 8) & 255) as f32 / 255.0, b: (v & 255) as f32 / 255.0, a: 1.0 }
    }
    pub fn alpha(self, a: f64) -> Color { Color { a: a.clamp(0.0, 1.0) as f32, ..self } }
    pub fn lightness(self) -> f32 { (self.r.max(self.g).max(self.b) + self.r.min(self.g).min(self.b)) / 2.0 }
    fn premultiplied(self) -> u32 {
        let byte = |v: f32| (v * 255.0 + 0.5) as u32;
        let a = byte(self.a);
        scale(byte(self.r) << 16 | byte(self.g) << 8 | byte(self.b), a) | a << 24
    }
}

/// All four channels times a / 255.
#[inline(always)]
fn scale(v: u32, a: u32) -> u32 {
    let odd = (v & 0xff00ff) * a;
    let odd = ((odd + ((odd >> 8) & 0xff00ff) + 0x800080) >> 8) & 0xff00ff;
    let even = ((v >> 8) & 0xff00ff) * a;
    odd | ((even + ((even >> 8) & 0xff00ff) + 0x800080) & 0xff00ff00)
}
#[inline(always)]
fn over(top: u32, below: u32) -> u32 { top + scale(below, 255 - (top >> 24)) }

pub struct Image { pub width: usize, pub height: usize, pub pixels: Vec<u32> }

impl Image {
    pub fn new(width: usize, height: usize) -> Image { Image { width, height, pixels: vec![0; width * height] } }

    /// Draws `paint` of every pixel of `top` over this image, shifted by whole pixels.
    pub fn draw(&mut self, top: &Image, dx: i32, dy: i32, paint: impl Fn(u32) -> u32) {
        let (width, height) = (self.width as i32, self.height as i32);
        let (x0, x1) = (dx.max(0), (dx + top.width as i32).min(width));
        if x0 >= x1 {
            return;
        }
        for y in dy.max(0)..(dy + top.height as i32).min(height) {
            let (to, from) = ((y * width) as usize, (y - dy) as usize * top.width);
            let out = &mut self.pixels[to + x0 as usize..to + x1 as usize];
            let src = &top.pixels[from + (x0 - dx) as usize..from + (x1 - dx) as usize];
            for (d, &s) in out.iter_mut().zip(src) {
                if s != 0 {
                    let s = paint(s);
                    *d = if s >> 24 == 255 { s } else { over(s, *d) };
                }
            }
        }
    }
    /// `v` times an opacity of 0..=255.
    pub fn faded(v: u32, opacity: u32) -> u32 { scale(v, opacity) }
}

/// Memory that is worth keeping between shapes and frames.
#[derive(Default)]
pub struct Scratch {
    cells: Vec<f32>,             // change of the covered area from one pixel to the next, one spare column pair per row
    rows: Vec<(u32, u32)>,       // touched columns of each row, half open
    line: Vec<P2>,
    ring: Vec<P2>,
    pub planes: [Vec<u32>; 4],   // for fill_corners
}

struct Cells<'a> { cells: &'a mut [f32], rows: &'a mut [(u32, u32)], width: usize, height: usize, top: usize, bottom: usize }

impl Cells<'_> {
    fn polygon(&mut self, points: &[P2]) {
        let Some(&last) = points.last() else { return };
        let mut from = last;
        for &to in points {
            self.edge(from, to);
            from = to;
        }
    }

    /// Adds what lies to the right of an edge.
    fn edge(&mut self, from: P2, to: P2) {
        debug_assert!((from.x + from.y + to.x + to.y).is_finite());
        let (direction, (x0, y0), (x1, y1)) = if from.y < to.y {
            (1.0f32, (from.x as f32, from.y as f32), (to.x as f32, to.y as f32))
        } else {
            (-1.0f32, (to.x as f32, to.y as f32), (from.x as f32, from.y as f32))
        };
        if y0 >= y1 || y1 <= 0.0 || y0 >= self.height as f32 {
            return;
        }
        let slope = (x1 - x0) / (y1 - y0);
        let mut x = if y0 < 0.0 { x0 - y0 * slope } else { x0 };
        let y0 = y0.max(0.0);
        let (first, end) = (y0 as i32 as usize, up(y1).min(self.height));
        self.top = self.top.min(first);
        self.bottom = self.bottom.max(end);
        let (limit, stride) = (self.width as f32, self.width + 2);
        for row in first..end {
            let part = (row as f32 + 1.0).min(y1) - (row as f32).max(y0);
            let next = x + slope * part;
            let (left, right) = if x < next { (x, next) } else { (next, x) };
            let (left, right) = (left.clamp(0.0, limit), right.clamp(0.0, limit));
            x = next;
            let d = direction * part;
            let first = left as i32 as usize;
            let end = up(right).max(first + 1);
            let cells = &mut self.cells[row * stride + first..=row * stride + end];
            let touched = &mut self.rows[row];
            *touched = (touched.0.min(first as u32), touched.1.max(end as u32 + 1));
            if let [a, b] = cells {
                let rest = d * (0.5 * (left + right) - first as f32);
                *a += d - rest;
                *b += rest;
                continue;
            }
            let steep = 1.0 / (right - left);
            let (into, out) = (left - first as f32, right - (end - 1) as f32);
            let mut before = 0.0;   // share of the row that lies left of the pixel's right border, so far
            let count = cells.len();
            for (i, cell) in cells.iter_mut().enumerate() {
                let share = if i == 0 {
                    0.5 * steep * (1.0 - into) * (1.0 - into)
                } else if i + 2 < count {
                    steep * (i as f32 + 0.5 - into)
                } else if i + 2 == count {
                    1.0 - 0.5 * steep * out * out
                } else {
                    1.0
                };
                *cell += d * (share - before);
                before = share;
            }
        }
    }

    /// The outline of a round pen's stroke along a line.
    fn stroke(&mut self, line: &[P2], closed: bool, radius: f64, ring: &mut Vec<P2>) {
        let n = line.len();
        let step = 2.0 * (1.0 - TOLERANCE / radius.max(TOLERANCE)).acos();
        let normal = |a: P2, b: P2| {
            let d = b - a;
            p2(-d.y, d.x) * (radius / (d.x * d.x + d.y * d.y).sqrt())
        };
        ring.clear();
        for back in [false, true] {
            let at = |i: usize| if back { line[n - 1 - i % n] } else { line[i % n] };
            let mut before = if closed { normal(at(n - 1), at(0)) } else { P2::ZERO };
            for i in 0..n {
                let here = at(i);
                let after = if closed || i + 1 < n { normal(here, at(i + 1)) } else { -before };
                if i == 0 && !closed {
                    ring.push(here + after);   // the cap before it was drawn at the end of the other side
                } else {
                    let room = size(here - at(i + n - 1)).min(size(at(i + 1) - here)) / 2.0;
                    join(ring, here, before, after, radius, step, if closed || i + 1 < n { room } else { f64::MAX });
                }
                before = after;
            }
            if closed {
                self.polygon(ring);
                ring.clear();
            }
        }
        if !closed {
            self.polygon(ring);
        }
    }

    /// Hands out all touched rows, as changes of the covered area from pixel to pixel, and forgets them.
    fn sweep(&mut self, mut row: impl FnMut(usize, usize, &[f32])) {
        let stride = self.width + 2;
        for y in self.top..self.bottom {
            let (first, end) = std::mem::replace(&mut self.rows[y], (u32::MAX, 0));
            if first < end {
                let cells = &mut self.cells[y * stride + first as usize..y * stride + end as usize];
                row(y, first as usize, &cells[..cells.len().min(self.width.saturating_sub(first as usize))]);
                cells.fill(0.0);
            }
        }
        (self.top, self.bottom) = (usize::MAX, 0);
    }
}

fn join(ring: &mut Vec<P2>, at: P2, before: P2, after: P2, radius: f64, step: f64, room: f64) {
    let (turn, along, square) = (before.x * after.y - before.y * after.x, before.dot(after), radius * radius);
    let outside = turn <= 0.0 || room == f64::MAX;   // also straight on, and straight back
    // One corner is enough for a gentle turn. The tangent of half the angle is turn / (square + along).
    // For very thin pens the step is large; the lower limit keeps a line that turns straight back out of this branch.
    if (outside && along >= square * (1.0 - step * step / 2.0).max(-0.5)) || (!outside && radius * turn <= room * (square + along)) {
        ring.push(at + (before + after) * (square / (square + along)));
    } else if outside {
        let angle = turn.atan2(along).abs();
        let parts = (angle / step).ceil();
        let part = -angle / parts;
        let (s, c) = part.sin_cos();
        let mut arm = before;
        ring.push(at + arm);
        for _ in 1..parts as i32 {
            arm = p2(arm.x * c - arm.y * s, arm.x * s + arm.y * c);
            ring.push(at + arm);
        }
        ring.push(at + after);
    } else {   // through the middle, so that every point of the stroke is wound the same way round
        ring.extend([at + before, at, at + after]);
    }
}

#[derive(Clone, Copy, PartialEq)]
pub enum Rule { OddEven, Winding }

pub struct Painter<'a> {
    pub image: &'a mut Image,
    pub scratch: &'a mut Scratch,
    pub map: Map,
    clip: Option<Clip>,
}

type Clip = Vec<f32>;

impl<'a> Painter<'a> {
    pub fn new(image: &'a mut Image, scratch: &'a mut Scratch, map: Map) -> Painter<'a> {
        let size = (image.width + 2) * image.height;
        if scratch.cells.len() < size {
            scratch.cells.resize(size, 0.0);
        }
        if scratch.rows.len() < image.height {
            scratch.rows.resize(image.height, (u32::MAX, 0));
        }
        Painter { image, scratch, map, clip: None }
    }

    /// Finds the pixels that a shape covers and calls `each` with their place in a row and the share of them, 0..=1.
    #[inline(always)]
    fn cover(&mut self, path: &Path, pen: Option<f64>, rule: Rule, mut each: impl FnMut(&mut u32, usize, usize, f32)) {
        let Scratch { cells, rows, line, ring, .. } = &mut *self.scratch;
        let mut cells = Cells { cells, rows, width: self.image.width, height: self.image.height, top: usize::MAX, bottom: 0 };
        let radius = pen.unwrap_or(0.0) / 2.0 * self.map.zoom();
        path.flatten(self.map, line, |line, closed| if pen.is_some() { cells.stroke(line, closed, radius, ring) } else { cells.polygon(line) });
        let (width, clip, image) = (self.image.width, &self.clip, &mut *self.image);
        cells.sweep(|y, first, changes| {
            let start = y * width + first;
            let pixels = &mut image.pixels[start..start + changes.len()];
            let (mut sum, mut share) = (0.0f32, 0.0f32);
            let mut next = |change: f32| {
                if change != 0.0 {   // mostly it is the same as for the pixel before
                    sum += change;
                    share = match rule {
                        Rule::Winding => sum.abs().min(1.0),
                        Rule::OddEven => {   // every other layer is a hole
                            let half = sum.abs() * 0.5;
                            let over = (half - half as i32 as f32) * 2.0;
                            over.min(2.0 - over)
                        }
                    };
                }
                share
            };
            if let Some(clip) = clip {
                for (i, ((pixel, &change), &part)) in pixels.iter_mut().zip(changes).zip(&clip[start..]).enumerate() {
                    each(pixel, first + i, y, next(change) * part);
                }
            } else {
                for (i, (pixel, &change)) in pixels.iter_mut().zip(changes).enumerate() {
                    each(pixel, first + i, y, next(change));
                }
            }
        });
    }

    fn paint(&mut self, path: &Path, pen: Option<f64>, rule: Rule, color: Color) {
        let color = color.premultiplied();
        let opaque = color >> 24 == 255;
        self.cover(path, pen, rule, |pixel, _, _, share| {
            let share = (share * 255.0 + 0.5) as i32 as u32;
            if share == 255 && opaque {
                *pixel = color;
            } else if share > 0 {
                *pixel = over(scale(color, share), *pixel);
            }
        });
    }
    pub fn fill(&mut self, path: &Path, color: Color) { self.paint(path, None, Rule::OddEven, color); }
    pub fn stroke(&mut self, path: &Path, width: f64, color: Color) { self.paint(path, Some(width), Rule::Winding, color); }

    /// Black that fades out from 0.3 of the way between the middle and the edge of the shape's box.
    pub fn fill_soft(&mut self, path: &Path, strength: f64) {
        let (low, high) = path.bounds();
        let (low, high) = (self.map.of(low), self.map.of(high));
        let (middle, size) = ((low + high) / 2.0, (high - low) / 2.0);
        self.cover(path, None, Rule::OddEven, |pixel, x, y, share| {
            let (u, v) = ((x as f64 + 0.5 - middle.x) / size.x, (y as f64 + 0.5 - middle.y) / size.y);
            let fade = ((1.0 - (u * u + v * v).sqrt()) / 0.7).clamp(0.0, 1.0);
            *pixel = over(((f64::from(share) * fade * strength + 0.5) as u32) << 24, *pixel);
        });
    }

    pub fn set_clip(&mut self, path: Option<&Path>) {
        self.clip = None;
        if let Some(path) = path {
            let width = self.image.width;
            let mut mask = vec![0.0; self.image.pixels.len()];
            self.cover(path, None, Rule::OddEven, |_, x, y, share| mask[y * width + x] = share);
            self.clip = Some(mask);
        }
    }
}
