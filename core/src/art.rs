// SPDX-FileCopyrightText: 2026 Cat and Mouse contributors
// SPDX-License-Identifier: GPL-2.0-or-later
//! Draws the cat. It is a small 3D puppet (rig.rs), so one description of a pose serves all eight facings; this file projects
//! it onto a canvas of 96 x 96 units with a camera tilted by 20 degrees, and inks it. props.rs adds hearts, stars and so on.
use crate::geom::{Map, P2, Quat, V3, p2, v3};
use crate::props::*;
use crate::raster::{Color, Image, Painter, Path, Scratch};
use crate::rig::{Eyes, Rig, rig_for};
use crate::{Facing, Pose};
use std::f64::consts::PI;

/// Everything is drawn on a square of this many units.
pub const CANVAS: f64 = 96.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Style {
    /// A flat silhouette with a light rim.
    Sticker,
    /// Dark outlines around every part.
    Inked,
    /// A sticker without the light in its eyes.
    Matte,
    /// The same without a nose: hardly more than a silhouette with eyes.
    Shadow,
}
impl Style {
    pub const ALL: [Style; 4] = [Style::Sticker, Style::Inked, Style::Matte, Style::Shadow];
    /// By its place in the settings. Numbers without a style, as from a newer version, count as the first one.
    pub fn of(number: u32) -> Style { Style::ALL.get(number as usize).copied().unwrap_or(Style::Sticker) }
}

/// Colours as 0xRRGGBB. `outline` is the rim of every style but Inked.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Palette { pub fur: u32, pub patch: u32, pub eye: u32, pub outline: u32, pub style: Style }

/// Calico, Black, Orange, Gray, Siamese, White; anything else is Calico.
pub fn builtin_palette(id: u32, style: Style) -> Palette {
    let [fur, patch, eye, outline] = match (style, id) {
        (Style::Inked, 1) => [0x353342, 0x4d4a60, 0x9ae8bc, 0x8c86ae],
        (Style::Inked, 2) => [0xf9b96e, 0xe08036, 0x5c8a3c, 0x4a2c1f],
        (Style::Inked, 3) => [0xbdc4d0, 0x8690a4, 0xe9b044, 0x363a47],
        (Style::Inked, 4) => [0xf8edde, 0x866050, 0x5aaaf0, 0x3d2b29],
        (Style::Inked, 5) => [0xffffff, 0xe4e0ec, 0x55a8cc, 0x504e60],
        (Style::Inked, _) => [0xfff4e2, 0xe79a4c, 0x3b2a2a, 0x3b2a2a],
        (_, 1) => [0x121115, 0x4a4752, 0xf0b23c, 0xfdfcf8],
        (_, 2) => [0xef933a, 0xb45c1e, 0x2a1c18, 0xfdfcf8],
        (_, 3) => [0x8d96a8, 0x5b6376, 0xf3c455, 0xfdfcf8],
        (_, 4) => [0xe9d3b8, 0x5a3e36, 0x4b9fec, 0xfdfcf8],
        (_, 5) => [0xe9e7f0, 0xb9b4c8, 0x459cc6, 0xfdfcf8],
        _ => [0xfbe6c8, 0xe28c3c, 0x2f2222, 0xfdfcf8],
    };
    Palette { fur, patch, eye, outline, style }
}

const TIMINGS: [(i32, i32, bool); Pose::COUNT] = [   // frames, ms, loops
    (12, 180, true), (8, 70, true), (8, 50, true), (12, 200, true), (8, 110, true), (6, 130, false), (12, 220, true), (10, 90, false), (6, 50, false),
    (6, 50, false), (7, 55, false), (6, 90, true), (28, 65, false), (32, 75, true), (10, 110, false), (6, 90, true), (8, 55, true),
];
pub const fn frame_count(pose: Pose) -> i32 { TIMINGS[pose as usize].0 }
pub const fn frame_duration_ms(pose: Pose) -> i32 { TIMINGS[pose as usize].1 }
/// One-shot poses play once and hold their last frame.
pub const fn is_looping(pose: Pose) -> bool { TIMINGS[pose as usize].2 }

/// The canvas point that sits exactly on the pointer hotspot. The paws of the swat poses and of Drag land here, and no
/// other pose may cover it, so users can see what they are pointing at.
pub fn anchor(facing: Facing) -> P2 {
    match facing {
        Facing::Up => p2(26.0, 14.0),
        Facing::UpLeft | Facing::UpRight => mirrored(p2(15.0, 16.0), facing),
        Facing::DownLeft | Facing::DownRight => mirrored(p2(19.0, 87.0), facing),
        Facing::Down => p2(48.0, 89.0),
        Facing::Left | Facing::Right => mirrored(p2(14.0, 76.0), facing),
    }
}

const LINE: f64 = 2.6;        // outline width
const SIZE: f64 = 0.95;       // of the puppet; leaves room for the rim and for a tail that streams behind
const RIM: f64 = 2.5;         // light border of a sticker
const TILT: f32 = 0.342;      // the camera looks down by 20 degrees: sine and cosine
const UPRIGHT: f32 = 0.940;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Coat { Patches, Stripes, Points, Plain }

fn coat_of(palette: &Palette) -> Coat {
    match (1..=5).find(|&id| *palette == builtin_palette(id, palette.style)) {
        Some(2 | 3) => Coat::Stripes,
        Some(4) => Coat::Points,
        Some(_) => Coat::Plain,
        None => Coat::Patches,
    }
}

fn mix(a: Color, b: Color, t: f32) -> Color {
    Color { r: a.r + (b.r - a.r) * t, g: a.g + (b.g - a.g) * t, b: a.b + (b.b - a.b) * t, a: 1.0 }
}

/// Custom coats keep the default outline and eyes, which would vanish on dark fur.
fn distinct(color: u32, fur: u32) -> Color {
    let part = |v: u32, shift: u32| ((v >> shift) & 255) as i32;
    let difference: i32 = [16, 8, 0].iter().map(|&s| (part(color, s) - part(fur, s)).abs()).sum();
    let gray = (part(fur, 16) * 11 + part(fur, 8) * 16 + part(fur, 0) * 5) / 32;
    if difference > 180 { Color::rgb(color) } else { mix(Color::rgb(fur), if gray < 128 { Color::WHITE } else { Color::BLACK }, 0.5) }
}

fn rightward(facing: Facing) -> bool { matches!(facing, Facing::UpRight | Facing::Right | Facing::DownRight) }
fn mirrored(p: P2, facing: Facing) -> P2 { if rightward(facing) { p2(CANVAS - p.x, p.y) } else { p } }
fn remainder(a: f32, b: f32) -> f32 { a - b * (a / b).round_ties_even() }

/// Where the ground below the cat sits on the canvas, for leftward facings.
fn ground_of(facing: Facing) -> P2 {
    match facing {
        Facing::Up => p2(52.0, 83.0),
        Facing::UpLeft | Facing::UpRight => p2(51.0, 83.0),
        Facing::DownLeft | Facing::DownRight => p2(55.0, 78.0),
        Facing::Down => p2(48.0, 74.0),
        Facing::Left | Facing::Right => p2(54.0, 83.0),
    }
}

/// World axes: x right, y away from the viewer, z up.
fn flat(p: V3) -> P2 { p2(f64::from(p.x), -f64::from(p.z * UPRIGHT + p.y * TILT)) }

/// Direction on the unit sphere: yaw to the ball's left, lift upwards, in degrees.
fn direction(yaw: f32, lift: f32) -> V3 {
    let ((sy, cy), (sl, cl)) = (yaw.to_radians().sin_cos(), lift.to_radians().sin_cos());
    v3(cl * cy, cl * sy, sl)
}

/// An ellipsoid in world space, plus the means to draw on its surface.
#[derive(Clone, Copy)]
struct Ball { centre: V3, radii: V3, turn: Quat }

impl Ball {
    fn point(&self, unit: V3) -> V3 { self.centre + self.turn.rotate(unit.times(self.radii)) }
    fn viewer(&self) -> V3 {
        self.turn.inverse().rotate(v3(0.0, -UPRIGHT, TILT)).times(v3(1.0 / self.radii.x, 1.0 / self.radii.y, 1.0 / self.radii.z)).normalized()
    }
    fn facing(&self, unit: V3) -> f32 { unit.dot(self.viewer()) }

    fn outline(&self) -> Path {
        // The shadow of an ellipsoid is an ellipse: the unit circle mapped by the square root of A * A^T.
        let [a, b, c] = [v3(self.radii.x, 0.0, 0.0), v3(0.0, self.radii.y, 0.0), v3(0.0, 0.0, self.radii.z)].map(|axis| flat(self.turn.rotate(axis)));
        let xx = a.x * a.x + b.x * b.x + c.x * c.x;
        let yy = a.y * a.y + b.y * b.y + c.y * c.y;
        let xy = a.x * a.y + b.x * b.y + c.x * c.y;
        let root = (xx * yy - xy * xy).max(0.0).sqrt();
        let norm = (xx + yy + 2.0 * root).sqrt();
        let o = flat(self.centre);
        Path::circle(Map { a: (xx + root) / norm, b: xy / norm, c: xy / norm, d: (yy + root) / norm, e: o.x, f: o.y })
    }

    /// A round marking as seen by the viewer. Points on the far side slide to the rim, so it wraps around the edge.
    fn spot(&self, middle: V3, size: f32, stretch: f32) -> Path {
        const POINTS: usize = 28;
        let eye = self.viewer();
        let across = v3(0.0, 0.0, 1.0).cross(middle).normalized();
        let up = middle.cross(across);
        let (s, c) = size.to_radians().sin_cos();
        let mut visible = false;
        let shape: [P2; POINTS] = std::array::from_fn(|i| {
            let (sa, ca) = (i as f32 * std::f32::consts::TAU / POINTS as f32).sin_cos();
            let mut unit = (middle * c + (across * ca + up * sa * stretch) * s).normalized();
            let depth = unit.dot(eye);
            visible |= depth > 0.0;
            if depth < 0.0 {
                unit = (unit - eye * depth).normalized();
            }
            flat(self.point(unit))
        });
        if visible { Path::polygon(&shape) } else { Path::default() }
    }
}

/// The skin around two circles, with slightly convex sides to keep the body soft.
fn hull(a: P2, ra: f64, b: P2, rb: f64, bulge: f64) -> Path {
    let d = b - a;
    let length = d.length();
    if length <= (ra - rb).abs() {
        let r = ra.max(rb);
        return Path::ellipse(if ra > rb { a } else { b }, r, r);
    }
    let at = |c: P2, r: f64, angle: f64| c + p2(angle.to_radians().cos(), -angle.to_radians().sin()) * r;
    let axis = (-d.y).atan2(d.x).to_degrees();
    let half = ((ra - rb) / length).acos().to_degrees();
    let (middle, wide) = ((a + b) / 2.0, (ra + rb) / 2.0 + bulge);
    let mut path = Path::at(at(a, ra, axis - half));
    path.quad_to(at(middle, wide, axis - half), at(b, rb, axis - half));
    path.arc_to(b, rb, rb, axis - half, 2.0 * half);
    path.quad_to(at(middle, wide, axis + half), at(a, ra, axis + half));
    path.arc_to(a, ra, ra, axis + half, 360.0 - 2.0 * half);
    path.close();
    path
}

fn curve(points: &[P2; 3]) -> Path {
    let mut path = Path::at(points[0]);
    path.quad_to(points[1], points[2]);
    path
}

/// An inked cat is painted in one go. A sticker is painted twice: first its light rim, then the flat colours on top.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Layer { Ink, Rim, Flat }

struct Puppet<'r> {
    r: &'r Rig,
    fur: Color,
    patch: Color,
    iris: Color,
    outline: Color,
    coat: Coat,
    style: Style,
    layer: Layer,
    lines: Color,       // of the face
    pointer: P2,        // relative to the ground point
    heading: f32,
    body: Quat,
    hip: V3,
    chest: V3,
    spine: V3,
    flank: V3,
    back: V3,
    skull: Ball,
}

impl Puppet<'_> {
    fn new<'r>(r: &'r Rig, palette: &Palette, layer: Layer, heading: f32, pointer: P2) -> Puppet<'r> {
        const UP: V3 = v3(0.0, 0.0, 1.0);
        let body = Quat::about(UP, heading);
        let (hip, chest) = (body.rotate(r.hip), body.rotate(r.chest));
        let spine = (chest - hip).normalized();
        let flank = Quat::about(spine, r.roll).rotate(body.rotate(v3(0.0, 1.0, 0.0)));
        // Seen from the side the cat glances at the viewer, or else half of its face would be lost.
        // Seen from behind it looks straight ahead, so that both ears stay in sight.
        let off = remainder(270.0 - heading, 360.0);
        let away = off.abs();
        let glance = if away <= 90.0 { away * 0.79 } else { (away - 180.0) * 0.6 };
        let turn = Quat::about(UP, heading + if off < 0.0 { -glance } else { glance })
            * Quat::about(v3(0.0, 1.0, 0.0), r.nod - 12.0 * (away - glance).to_radians().cos())
            * Quat::about(v3(1.0, 0.0, 0.0), r.roll + r.tilt);
        let (fur, iris) = (Color::rgb(palette.fur), distinct(palette.eye, palette.fur));
        let outline = if layer == Layer::Ink { distinct(palette.outline, palette.fur) } else { Color::rgb(palette.outline) };
        let lines = match layer { Layer::Ink => outline, _ if fur.lightness() < 0.3 => iris, _ => Color::rgb(0x2f2222) };
        Puppet {
            r, fur, patch: Color::rgb(palette.patch), iris, outline, coat: coat_of(palette), style: palette.style, layer, lines, pointer, heading, body, hip, chest, spine, flank,
            back: spine.cross(flank), skull: Ball { centre: body.rotate(r.head), radii: v3(16.0, 18.0, 15.2), turn },
        }
    }

    /// room: distance to the edge of the canvas on the side away from the pointer; negative if that is the left one
    fn shadow(&self, p: &mut Painter, room: f64) {
        let middle = self.body.rotate((self.r.hip + self.r.chest) * 0.5 + v3(1.0, 0.0, 0.0));
        let ground = Ball { centre: v3(middle.x, middle.y, 0.0), radii: v3(25.0, 13.0, 0.01), turn: self.body }.outline();
        if self.layer == Layer::Ink {
            return p.fill(&ground, Color::BLACK.alpha(40.0 / 255.0));
        }
        // Soft, with a second one that stretches away from the pointer as in the light of a low sun.
        let (low, high) = ground.bounds();
        let centre = (low + high) / 2.0;
        let side = room.signum();
        let away = side * (side * centre.x + 10.0).min(room.abs() - 28.0);
        let long = Map::NONE.shifted(p2(away, centre.y - 1.0)).scaled(50.0 / (high.x - low.x), 0.75).shifted(-centre);
        p.fill_soft(&ground, 70.0);
        p.fill_soft(&ground.mapped(long), 45.0);
    }

    fn draw(&self, p: &mut Painter) {
        const TORSO: usize = 4;
        const TAIL: usize = 5;
        const HEAD: usize = 6;
        let r = self.r;
        let forward = self.body.rotate(v3(1.0, 0.0, 0.0));
        let head = -self.skull.centre.y;
        let mut parts = [(0.0f32, 0usize); 7];
        parts[0] = (-(self.hip.y + self.chest.y) / 2.0, TORSO);
        parts[1] = (-self.hip.y + 12.0 * forward.y - 1.0, TAIL);
        parts[2] = (head + 8.0, HEAD);
        let mut count = 3;
        for i in (0..4).filter(|&i| r.paw[i].z > -1.0) {
            let depth = if i < 2 && r.reach[i] > 0.0 && forward.y > 0.3 {   // stretched away from the viewer
                head + 7.0
            } else if i < 2 && r.hush {
                head + 9.0
            } else {
                -self.joint(i).y
            };
            parts[count] = (depth, i);
            count += 1;
        }
        parts[..count].sort_by(|a, b| a.0.total_cmp(&b.0));
        for &(_, part) in &parts[..count] {
            match part {
                TORSO => self.torso(p),
                TAIL => self.tail(p),
                HEAD => self.head(p),
                limb => self.limb(p, limb),
            }
        }
    }

    fn joint(&self, i: usize) -> V3 {
        let out = if i % 2 == 1 { -1.0 } else { 1.0 };
        if i < 2 { self.chest + self.spine * 1.5 + self.flank * (5.5 * out) - self.back * 3.0 } else { self.hip + self.flank * (6.0 * out) - self.back * 3.0 }
    }
    fn trunk(&self) -> Path { hull(flat(self.hip), f64::from(self.r.hip_r), flat(self.chest), f64::from(self.r.chest_r), 1.8) }

    /// Paints one piece of the cat; false if that was only its rim.
    fn piece(&self, p: &mut Painter, shape: &Path, color: Color) -> bool {
        let rim = self.layer == Layer::Rim;
        if rim {
            p.stroke(shape, 2.0 * RIM, self.outline);
        }
        p.fill(shape, if rim { self.outline } else { color });
        !rim
    }
    /// Parts to the front of a sticker have hardly any edge of their own.
    fn seam(&self) -> Color { mix(self.fur, self.patch, 0.8) }
    fn contour(&self, p: &mut Painter, shape: &Path) {
        if self.layer == Layer::Ink {
            p.stroke(shape, LINE, self.outline);
        }
    }

    fn torso(&self, p: &mut Painter) {
        let shape = self.trunk();
        if self.layer != Layer::Ink {   // without outlines a neck joins head and body to one silhouette
            self.piece(p, &hull(flat(self.chest), f64::from(self.r.chest_r) - 1.0, flat(self.skull.centre), 11.0, 1.8), self.fur);
        }
        if !self.piece(p, &shape, self.fur) {
            return;
        }
        let along = |t: f32| Ball {
            centre: self.hip + (self.chest - self.hip) * t, radii: v3(1.0, 1.0, 1.0) * (self.r.hip_r + (self.r.chest_r - self.r.hip_r) * t), turn: Quat::NONE,
        };
        if self.coat == Coat::Patches {
            p.set_clip(Some(&shape));
            p.fill(&along(0.4).spot((self.back + self.flank * 0.3).normalized(), 48.0, 1.0), self.patch);
        } else if self.coat == Coat::Stripes {
            p.set_clip(Some(&shape));
            for t in [-0.15, 0.3, 0.75] {
                let ring = along(t);
                let stripe: Vec<P2> = (-5..=5).filter_map(|a| {
                    let (s, c) = (a as f32 * 13.0).to_radians().sin_cos();
                    let unit = self.back * c + self.flank * s;
                    (ring.facing(unit) > -0.2).then(|| flat(ring.point(unit)))
                }).collect();
                p.stroke(&Path::polyline(&stripe), 3.0, self.patch);
            }
        }
        p.set_clip(None);
        self.contour(p, &shape);
    }

    fn tail(&self, p: &mut Painter) {
        let r = self.r;
        let root = flat(self.hip - self.spine * (r.hip_r - 3.0) + self.back * 3.0);
        // Seen from the front or the back the head would hide the tail, so it swings out further.
        let ahead = self.heading.to_radians().sin();
        let side = ahead * ahead;
        let swing = 1.0 + if self.layer != Layer::Ink && ahead < 0.0 { 0.6 } else { 0.35 } * (2.0 * side - 1.0).max(0.0)
            - if ahead < 0.0 { 3.6 * side * (1.0 - side) } else { 0.0 };
        let aside = if r.resting { -0.8 * remainder(self.heading, 180.0) } else { 0.0 };   // towards the nearer edge of the picture
        let turn = self.body * Quat::about(v3(0.0, 0.0, 1.0), aside);
        let seat = v3(r.hip.x, r.hip.y, 0.0);
        let [a, b, c] = r.tail.map(|q| flat(self.body.rotate(seat) + turn.rotate(q.times(v3(1.0, swing, 1.0)) - seat)));
        let mut path = Path::at(root);
        path.cubic_to(a, b, c);
        let point = |t: f64| {
            let u = 1.0 - t;
            root * (u * u * u) + a * (3.0 * u * u * t) + b * (3.0 * u * t * t) + c * (t * t * t)
        };
        if self.layer != Layer::Ink {   // slender, and thinner towards the tip
            const STEPS: i32 = 14;
            if self.layer == Layer::Flat {   // where it lies in front of the body, a thin line keeps it visible
                p.set_clip(Some(&self.trunk()));
                p.stroke(&path, 8.0, self.seam());
                p.set_clip(None);
            }
            let share = |i: i32| f64::from(i) / f64::from(STEPS);
            let radius = |i: i32| 4.3 - 2.1 * share(i);
            for i in 0..STEPS {
                let ring = match self.coat { Coat::Points => true, Coat::Patches => i > 6, Coat::Stripes => i > 4 && i % 3 == 2, Coat::Plain => false };
                // A wider piece looks the same as a stroke around it.
                let (rim, color) = if self.layer == Layer::Rim { (RIM, self.outline) } else { (0.0, if ring { self.patch } else { self.fur }) };
                p.fill(&hull(point(share(i)), radius(i) + rim, point(share(i + 1)), radius(i + 1) + rim, 0.0), color);
            }
            return;
        }
        p.stroke(&path, 7.5 + LINE, self.outline);
        p.stroke(&path, 7.5 - LINE, if matches!(self.coat, Coat::Plain | Coat::Stripes) { self.fur } else { self.patch });
        if self.coat == Coat::Stripes {
            // Bands with square ends, measured along the curve in pen widths.
            const SAMPLES: i32 = 96;
            let width = 7.5 - LINE;
            let (mut gone, mut left, mut right, mut last) = (0.0, Vec::new(), Vec::new(), root);
            for i in 1..=SAMPLES {
                let at = point(f64::from(i) / f64::from(SAMPLES));
                let d = at - last;
                let out = p2(-d.y, d.x) * (width / 2.0 / d.length().max(1e-6));
                if gone % (1.7 * width) < 0.6 * width {
                    left.extend([last + out, at + out]);
                    right.extend([last - out, at - out]);
                }
                gone += d.length();
                last = at;
                if (gone % (1.7 * width) >= 0.6 * width || i == SAMPLES) && !left.is_empty() {
                    left.extend(right.drain(..).rev());
                    p.fill(&Path::polygon(&left), self.patch);
                    left.clear();
                }
            }
        }
    }

    fn limb(&self, p: &mut Painter, i: usize) {
        let r = self.r;
        let front = i < 2;
        let odd = i % 2 == 1;
        let top = self.joint(i);
        let open = top.y < (self.hip.y + self.chest.y) / 2.0 + 1.0;
        let far = !open && self.flank.y * if odd { -1.0 } else { 1.0 } > 0.5;
        let a = flat(top);
        let mut b = flat(self.body.rotate(r.paw[i]) + v3(0.0, 0.0, 4.0));
        let reach = if front { r.reach[i] } else { 0.0 };
        if reach > 0.0 {
            let mut target = if r.hush { flat(self.skull.point(direction(if odd { -11.0 } else { 11.0 }, -24.0))) } else { self.pointer };
            if !r.hush && r.reach[0] == r.reach[1] {   // two paws side by side
                target = target + flat(self.flank * if odd { -3.5 } else { 3.5 }) + p2(if odd { 3.0 } else { -3.0 } * f64::from(self.flank.y.abs()), 0.0);
            }
            b = b + (target - b) * f64::from(reach);
        }
        // A leg shorter than its bones bends: hind knees forward, elbows backward.
        let spare = (17.0 * 17.0 - (b - a).dot(b - a)).max(0.0).sqrt();
        let knee = (a + b) / 2.0 + flat(self.body.rotate(v3(if front { -0.35 } else { 0.35 }, 0.0, 0.0))) * spare;
        let leg = curve(&[a, knee, b]);
        let width = 8.8;
        let paw = Path::ellipse(b, 4.8, 3.9);
        let paws = if self.coat == Coat::Points { self.patch } else { self.fur };
        if self.layer == Layer::Rim {
            p.stroke(&leg, width + 2.0 * RIM, self.outline);
            self.piece(p, &paw, self.outline);
            return;
        }
        if self.layer == Layer::Flat {
            // A paw in front of the cat would be lost in a flat colour, so it gets a thin line of its own.
            let marked = reach > 0.3 || (open && !front && spare > 12.0) || r.roll.abs() > 90.0;
            if marked {
                p.stroke(&leg, width + 1.6, self.seam());
                p.stroke(&paw, 1.6, self.seam());
            }
            p.stroke(&leg, width, self.fur);
            p.fill(&paw, paws);
            if marked {   // open the line where the leg meets the body
                p.fill(&Path::ellipse(a, width / 2.0 + 1.4, width / 2.0 + 1.4), self.fur);
            }
            return;
        }
        let fur = if far { mix(self.fur, self.outline, 0.12) } else { self.fur };
        p.stroke(&leg, width + LINE, self.outline);
        p.stroke(&paw, LINE * 2.0 - 1.0, self.outline);
        p.stroke(&leg, width - LINE, fur);
        p.fill(&paw, if self.coat == Coat::Points { self.patch } else { fur });
        if !open {
            return;
        }
        if !front && spare > 12.0 && r.roll.abs() < 20.0 {   // a folded hind leg hides behind its thigh, an arc on the flank
            let thigh = a + (knee - a) * 0.2 + p2(0.0, 0.5);
            let out = thigh - flat(self.hip);
            let mut arc = Path::default();
            arc.arc_to(thigh, 9.0, 9.0, (-out.y).atan2(out.x).to_degrees() - 80.0, 160.0);
            p.fill(&Path::ellipse(thigh, 9.0, 9.0), fur);
            p.stroke(&arc, LINE, self.outline);
        } else {   // open the outline where the leg meets the body
            p.fill(&Path::ellipse(a, width / 2.0 + 1.7, width / 2.0 + 1.7), fur);
        }
    }

    /// Draws a line (two points) or a curve (three) on the face, given as yaw/lift pairs in degrees.
    /// Nothing appears once a part of it is on the far side.
    fn face_line(&self, p: &mut Painter, degrees: [(f32, f32); 3], yaw: f32, width: f64, color: Color) {
        let units = degrees.map(|(x, y)| direction(yaw + x, y));
        if units.iter().all(|&unit| self.skull.facing(unit) >= 0.05) {
            p.stroke(&curve(&units.map(|unit| flat(self.skull.point(unit)))), width, color);
        }
    }

    fn ear(&self, p: &mut Painter, s: f32) {
        let skull = &self.skull;
        let at = |forward: f32, left: f32, up: f32| skull.centre + skull.turn.rotate(v3(forward, left, up));
        let down = self.r.ears;
        let tip = at(-1.0 - 5.0 * down, s * (14.5 + 5.0 * down), 24.0 - 8.0 * down);
        let base = at(0.0, s * 9.0, 9.5);
        let triangle = |size: f32| {
            // The base is a disc; its two outermost points as seen from the axis give the visible width.
            let o = flat(base);
            let axis = flat(tip) - o;
            let (out, forward) = (skull.turn.rotate(v3(0.0, 0.8, -0.6 * s)), skull.turn.rotate(v3(1.0, 0.0, 0.0)));
            let (mut left, mut right, mut least, mut most) = (o, o, 0.0, 0.0);
            for i in 0..16 {
                let (sa, ca) = (i as f32 * std::f32::consts::PI / 8.0).sin_cos();
                let q = flat(base + (out * ca * 8.0 + forward * sa * 5.0) * size);
                let turn = axis.x * (q.y - o.y) - axis.y * (q.x - o.x);
                if turn < least { (least, left) = (turn, q); }
                if turn > most { (most, right) = (turn, q); }
            }
            let peak = o + axis * (0.35 + 0.65 * f64::from(size));
            let mut path = Path::at(left);
            path.quad_to((left + peak) / 2.0 + (left - o) * 0.12, peak);
            path.quad_to((right + peak) / 2.0 + (right - o) * 0.12, right);
            path
        };
        let marked = self.coat == Coat::Points || (self.coat == Coat::Patches && s > 0.0);
        let color = if marked { self.patch } else { self.fur };
        let outer = triangle(1.0);
        if !self.piece(p, &outer, color) {
            return;
        }
        if skull.facing(v3(1.0, 0.0, 0.0)) > 0.0 {
            p.fill(&triangle(0.5), mix(Color::rgb(0xf29ca3), color, if self.layer == Layer::Ink { 0.25 } else { 0.6 }));
        }
        self.contour(p, &outer);
    }

    fn eye(&self, p: &mut Painter, s: f32) {
        let yaw = 27.0 * s;
        let skull = &self.skull;
        match self.r.eyes {
            Eyes::Closed => return self.face_line(p, [(-10.0, 1.0), (0.0, -13.0), (10.0, 1.0)], yaw, 2.2, self.lines),
            Eyes::Happy => return self.face_line(p, [(-10.0, -7.0), (0.0, 12.0), (10.0, -7.0)], yaw, 2.2, self.lines),
            Eyes::Squeeze => {
                for from in [8.0, -10.0] {
                    self.face_line(p, [(8.0 * s, from), (-7.0 * s, -1.0), (-7.0 * s, -1.0)], yaw, 2.2, self.lines);
                }
                return;
            }
            Eyes::Dizzy => {
                let units: [V3; 19] = std::array::from_fn(|i| {
                    let (a, size) = (i as f32 * 0.6, i as f32 * 0.72);
                    direction(yaw + size * a.cos(), size * a.sin() * 1.15 - 1.0)
                });
                if units.iter().all(|&unit| skull.facing(unit) >= 0.0) {
                    p.stroke(&Path::polyline(&units.map(|unit| flat(skull.point(unit)))), if self.layer == Layer::Ink { 1.7 } else { 1.3 }, self.lines);
                }
                return;
            }
            Eyes::Open | Eyes::Wide | Eyes::Sleepy => {}
        }
        let wide = self.r.eyes == Eyes::Wide;
        let middle = direction(yaw, -1.0);
        if skull.facing(middle) < 0.2 {
            return;
        }
        if self.r.eyes == Eyes::Sleepy {
            return p.fill(&skull.spot(direction(yaw, -4.0), 9.5, 0.6), self.iris);
        }
        let dark = self.iris.lightness() < 0.3;
        let bold = self.layer == Layer::Flat;
        let size = if wide { 13.0 } else { 11.0 } + if bold { 4.0 } else if dark { 0.0 } else { 1.5 };
        p.fill(&skull.spot(middle, size, if bold { 1.2 } else { 1.35 }), self.iris);
        if !dark {   // a coloured iris needs a pupil
            let (size, stretch) = match (bold, wide) { (true, true) => (12.0, 1.25), (true, false) => (10.0, 1.25), (false, true) => (8.0, 1.4), (false, false) => (5.0, 2.1) };
            p.fill(&skull.spot(middle, size, stretch), Color::rgb(0x221c26));
        }
        if matches!(self.style, Style::Sticker | Style::Inked) {
            p.fill(&Path::ellipse(flat(skull.point(direction(yaw, 6.0))) + p2(-0.9, -0.4), 1.25, 1.25), Color::WHITE);
        }
    }

    fn head(&self, p: &mut Painter) {
        self.ear(p, -1.0);
        self.ear(p, 1.0);
        let skull = &self.skull;
        let shape = skull.outline();
        if !self.piece(p, &shape, self.fur) {
            return;
        }
        let ink = self.layer == Layer::Ink;
        if ink || self.coat != Coat::Plain {
            p.set_clip(Some(&shape));
        }
        match self.coat {
            Coat::Patches => {
                p.fill(&skull.spot(direction(48.0, 42.0), 38.0, 1.0), self.patch);
                p.fill(&skull.spot(direction(150.0, 38.0), 30.0, 1.0), self.patch);
            }
            Coat::Points => p.fill(&skull.spot(direction(0.0, -22.0), 27.0, 1.0), self.patch),
            Coat::Stripes => {
                for s in [-1.0, 0.0, 1.0] {
                    for behind in [0.0, 180.0] {
                        self.face_line(p, [(20.0 * s, if s != 0.0 { 38.0 } else { 32.0 }), (26.0 * s, 50.0), (40.0 * s, 64.0)], behind, 2.4, self.patch);
                    }
                }
            }
            Coat::Plain => {}
        }
        if ink {
            for s in [-46.0, 46.0] {   // blushing cheeks
                p.fill(&skull.spot(direction(s, -17.0), 9.0, 0.7), Color::rgb(0xf28c96).alpha(110.0 / 255.0));
            }
        }
        p.set_clip(None);
        self.contour(p, &shape);
        for s in [-1.0, 1.0] {
            self.eye(p, s);
            if ink {
                self.whiskers(p, s);
            }
        }
        self.muzzle(p);
    }

    fn whiskers(&self, p: &mut Painter, s: f32) {
        let skull = &self.skull;
        for lift in [-8.0, -19.0] {
            let unit = direction(58.0 * s, lift);
            if skull.facing(unit) < 0.05 {
                continue;
            }
            let from = skull.point(unit);
            let end = from + skull.turn.rotate(v3(1.0 - 5.0 * self.r.ears, (9.0 - 4.0 * self.r.ears) * s, if lift < -10.0 { -2.0 } else { 1.0 }));
            p.stroke(&Path::polyline(&[flat(from), flat(end)]), 1.2, self.outline);
        }
    }

    fn muzzle(&self, p: &mut Painter) {
        let skull = &self.skull;
        let nose = direction(0.0, -15.0);
        if skull.facing(nose) < 0.1 {
            return;
        }
        let (mouth, ink) = (self.r.mouth, self.layer == Layer::Ink);
        if mouth > 0.05 {
            let size = 5.0 + 9.0 * mouth;
            let gape = skull.spot(direction(0.0, -22.0 - size), size, 1.1);
            p.fill(&gape, Color::rgb(0x9c2f3b));
            if ink {
                p.stroke(&gape, 1.6, self.lines);
            }
            p.set_clip(Some(&gape));
            p.fill(&skull.spot(direction(0.0, -24.0 - 2.0 * size), size * 0.7, 1.0), Color::rgb(0xf28c96));
            p.set_clip(None);
        } else if ink {
            for s in [-1.0, 1.0] {
                self.face_line(p, [(0.0, -19.0), (5.0 * s, -29.0), (11.0 * s, -23.0)], 0.0, 1.6, self.lines);
            }
        }
        if self.style != Style::Shadow {
            p.fill(&skull.spot(nose, 6.5, 0.75), Color::rgb(0xee8690));
        }
    }
}

/// Rounds off the inner corners between the pieces of a sticker, as if it had been cut out with scissors: blurring the
/// shape and cutting it at half strength leaves straight edges where they were and fills the corners.
fn fill_corners(image: &mut Image, radius: f64, color: u32, scratch: &mut Scratch) {
    let (width, height) = (image.width, image.height);
    let r = (radius.round() as usize).max(1);
    let [now, next, sums, padded] = &mut scratch.planes;
    for plane in [&mut *now, &mut *next] {
        plane.resize(width * height, 0);
    }
    for (sum, &pixel) in now.iter_mut().zip(&image.pixels) {
        *sum = pixel >> 24;
    }
    // Two box blurs in each direction come close enough to a round one. The canvas has an empty border, so nothing is
    // lost by treating the outside as empty. Whole numbers, not yet divided by the number of pixels, are exact and fast.
    let window = 2 * r + 1;
    padded.clear();
    padded.resize(width + 2 * window, 0);
    for _ in 0..2 {
        for (from, to) in now.chunks_exact(width).zip(next.chunks_exact_mut(width)) {
            padded[window..][..width].copy_from_slice(from);
            let mut sum: u32 = from.iter().take(r).sum();
            for ((to, new), old) in to.iter_mut().zip(&padded[window + r..]).zip(&padded[r..]) {
                sum = sum + new - old;
                *to = sum;
            }
        }
        sums.clear();
        sums.resize(width, 0);
        for row in next.chunks_exact(width).take(r) {
            sums.iter_mut().zip(row).for_each(|(sum, new)| *sum += new);
        }
        for (y, to) in now.chunks_exact_mut(width).enumerate() {
            if let Some(row) = next.chunks_exact(width).nth(y + r) {
                sums.iter_mut().zip(row).for_each(|(sum, new)| *sum += new);
            }
            if y > r {
                sums.iter_mut().zip(&next[(y - r - 1) * width..]).for_each(|(sum, old)| *sum -= old);
            }
            to.copy_from_slice(sums);
        }
    }
    let (steep, whole) = (1.6 * r as f32 + 1.0, 255.0 * (window * window * window * window) as f32);
    let least = (whole * (0.5 - 0.5 / steep)) as u32;
    for (pixel, &blurred) in image.pixels.iter_mut().zip(&*now) {
        if blurred > least && *pixel >> 24 != 255 {
            let cover = ((blurred as f32 / whole - 0.5) * steep + 0.5).clamp(0.0, 1.0);
            let below = Image::faded(color | 0xff00_0000, (cover * 255.0 + 0.5) as u32);
            *pixel += Image::faded(below, 255 - (*pixel >> 24));
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FrameSpec {
    pub pose: Pose,
    pub frame: i32,             // 0..frame_count()
    pub facing: Facing,
    pub loudness: f64,          // 0..1, only used by Meow: size of the speech bubble
    pub tail: f64,              // -1..1: 0 as the pose has it, 1 streaming out behind, -1 swung forward over the back
    pub spinner: Option<i32>,   // also show that a program is busy, at this step (0..8); Load does by itself
}

/// Draws one frame of `size` x `size` physical pixels. Takes `spec` as it is; Key::of() brings any value into its limits.
pub fn render(spec: &FrameSpec, palette: &Palette, size: usize, scratch: &mut Scratch) -> Image {
    let scale = size as f64 / CANVAS;
    let mut image = Image::new(size, size);
    let FrameSpec { pose, frame, facing, loudness, tail, spinner } = *spec;
    let turns = f64::from(frame) / f64::from(frame_count(pose));

    let right = rightward(facing);
    let to_viewer = 180.0 - 45.0 * facing as i32 as f32;   // 0 = right, 90 = away from the viewer
    let sideways = if right { 0.0 } else { 180.0 };
    let rig = rig_for(pose, frame as usize, loudness, tail, right);
    let mut ground = mirrored(ground_of(facing), facing);
    let pointer = anchor(facing);
    let free = if right { -1.0f64 } else { 1.0 };   // the half of the canvas away from the pointer, 1 = right
    let heading = to_viewer + rig.spin * 360.0 * free as f32 + rig.side * remainder(sideways - to_viewer, 360.0);
    ground.x += (CANVAS / 2.0 - ground.x) * (f64::from(rig.spin) * PI).sin();   // room to swing the head round
    if matches!(pose, Pose::Idle | Pose::Walk | Pose::Run) {   // or for the tail behind
        ground.x -= 5.5 * free * tail.max(0.0) * f64::from(to_viewer.to_radians()).cos().powi(2);
    }
    let sticker = palette.style != Style::Inked;
    let accent = Color::rgb(if sticker { 0xf2a51f } else { 0x4a90d9 });
    let canvas = Map::NONE.scaled(scale, scale);
    if pose == Pose::SpinFall && rig.spin < 1.0 {
        draw_whirl(&mut Painter::new(&mut image, scratch, canvas), accent, ground, free, f64::from(frame) * 0.15);
    }
    let mut reach = pointer - ground;
    if sticker {
        // The rim must not run into the edge of the canvas: below the ears of a cat on its back or rolled up, and
        // around the paws, which therefore touch the pointer with their tips.
        ground.y -= if pose == Pose::Roll { 3.5 } else { 1.0 + 1.5 * (1.0 - f64::from(rig.roll.to_radians().cos())) };
        reach = pointer - ground;
        reach = reach - reach * (2.2 / reach.length());
    }
    reach = reach / SIZE;
    let stage = canvas.shifted(ground);
    Puppet::new(&rig, palette, if sticker { Layer::Flat } else { Layer::Ink }, heading, reach)
        .shadow(&mut Painter::new(&mut image, scratch, stage), if free > 0.0 { CANVAS - ground.x } else { -ground.x });
    let mut place = stage.scaled(SIZE, SIZE);
    if pose == Pose::Roll {   // the ball turns, its shadow does not
        let hub = p2(0.0, -19.0);
        place = place.shifted(hub).rotated(-free * 360.0 * turns).shifted(-hub);
    }
    if sticker {
        for layer in [Layer::Rim, Layer::Flat] {
            let mut cut = Image::new(size, size);
            Puppet::new(&rig, palette, layer, heading, reach).draw(&mut Painter::new(&mut cut, scratch, place));
            fill_corners(&mut cut, 2.2 * scale, if layer == Layer::Rim { palette.outline } else { palette.fur }, scratch);
            if layer == Layer::Rim {
                // A faint dark edge, or else light cats would vanish on a light window.
                for (x, y) in [(0.0f64, 1.0f64), (0.7, 0.4), (-0.7, 0.4), (0.0, -0.5)] {
                    image.draw(&cut, (x * scale).round() as i32, (y * scale).round() as i32, |v| Image::faded(v & 0xff00_0000, 32));
                }
            }
            image.draw(&cut, 0, 0, |v| v);
        }
    } else {
        Puppet::new(&rig, palette, Layer::Ink, heading, reach).draw(&mut Painter::new(&mut image, scratch, place));
    }

    let p = &mut Painter::new(&mut image, scratch, canvas);
    let corner = p2(if free > 0.0 { 82.0 } else { 14.0 }, 14.0);
    match pose {
        Pose::SwatLeft | Pose::SwatRight if frame > 0 && frame < 4 => draw_impact(p, accent, pointer, pointer - ground, 8.5, f64::from(4 - frame) / 3.0),
        Pose::BothPaws if frame > 1 && frame < 5 => draw_impact(p, accent, pointer, pointer - ground, 11.5, f64::from(5 - frame) / 3.0),
        Pose::SpinFall if rig.roll.abs() > 170.0 => draw_stars(p, accent, ground + p2(-16.0 * free, -42.0), free, f64::from(frame) / 9.0),
        Pose::Meow => draw_bubble(p, free, 2.0, loudness),
        Pose::Load => draw_spinner(p, accent, corner, turns),
        Pose::Purr => {
            draw_tremble(p, p2(CANVAS / 2.0, 66.0), 38.0, frame % 2 == 1);
            draw_hearts(p, p2(if free > 0.0 { 80.0 } else { 16.0 }, 28.0), free, (4.0 * turns) % 1.0);
        }
        Pose::Sleep => draw_snores(p, accent, ground + p2(-4.0 * free, -38.0), free, turns),
        _ => {}
    }
    if let Some(step) = spinner {
        draw_spinner(p, accent, corner, f64::from(step) / 8.0);
    }
    image
}

/// The marker at the pointer hotspot: a dot with a light ring.
pub fn render_dot(size: usize, color: u32) -> Image {
    let (mut image, mut scratch) = (Image::new(size, size), Scratch::default());
    let (whole, ring) = (size as f64, size as f64 / 6.0);   // makes it visible on dark and light backgrounds
    let circle = Path::ellipse(p2(whole / 2.0, whole / 2.0), (whole - ring) / 2.0, (whole - ring) / 2.0);
    let mut p = Painter::new(&mut image, &mut scratch, Map::NONE);
    p.fill(&circle, Color::rgb(color));
    p.stroke(&circle, ring, Color::WHITE);
    image
}
