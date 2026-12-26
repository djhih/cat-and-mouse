// SPDX-FileCopyrightText: 2026 Cat and Mouse contributors
// SPDX-License-Identifier: GPL-2.0-or-later
//! The little geometry that the cat needs.
use std::ops::{Add, AddAssign, Div, Mul, Neg, Sub};

#[repr(C)]   // goes through the C interface as it is
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct P2 { pub x: f64, pub y: f64 }
pub const fn p2(x: f64, y: f64) -> P2 { P2 { x, y } }

impl P2 {
    pub const ZERO: P2 = p2(0.0, 0.0);
    pub fn length(self) -> f64 { self.x.hypot(self.y) }
    pub fn dot(self, o: P2) -> f64 { self.x * o.x + self.y * o.y }
    /// Equal but for rounding, like QPointF's operator==.
    pub fn near(self, o: P2) -> bool {
        fn close(a: f64, b: f64) -> bool {
            if a == 0.0 || b == 0.0 { (a - b).abs() <= 1e-12 } else { (a - b).abs() * 1e12 <= a.abs().min(b.abs()) }
        }
        close(self.x, o.x) && close(self.y, o.y)
    }
}
impl Add for P2 { type Output = P2; fn add(self, o: P2) -> P2 { p2(self.x + o.x, self.y + o.y) } }
impl Sub for P2 { type Output = P2; fn sub(self, o: P2) -> P2 { p2(self.x - o.x, self.y - o.y) } }
impl Mul<f64> for P2 { type Output = P2; fn mul(self, f: f64) -> P2 { p2(self.x * f, self.y * f) } }
impl Div<f64> for P2 { type Output = P2; fn div(self, f: f64) -> P2 { p2(self.x / f, self.y / f) } }
impl Neg for P2 { type Output = P2; fn neg(self) -> P2 { p2(-self.x, -self.y) } }

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct V3 { pub x: f32, pub y: f32, pub z: f32 }
pub const fn v3(x: f32, y: f32, z: f32) -> V3 { V3 { x, y, z } }

impl V3 {
    pub fn dot(self, o: V3) -> f32 { self.x * o.x + self.y * o.y + self.z * o.z }
    pub fn cross(self, o: V3) -> V3 { v3(self.y * o.z - self.z * o.y, self.z * o.x - self.x * o.z, self.x * o.y - self.y * o.x) }
    pub fn normalized(self) -> V3 {
        let length = self.dot(self).sqrt();
        if length <= 1e-5 { V3::default() } else { self * (1.0 / length) }
    }
    /// Component by component.
    pub fn times(self, o: V3) -> V3 { v3(self.x * o.x, self.y * o.y, self.z * o.z) }
}
impl Add for V3 { type Output = V3; fn add(self, o: V3) -> V3 { v3(self.x + o.x, self.y + o.y, self.z + o.z) } }
impl Sub for V3 { type Output = V3; fn sub(self, o: V3) -> V3 { v3(self.x - o.x, self.y - o.y, self.z - o.z) } }
impl Mul<f32> for V3 { type Output = V3; fn mul(self, f: f32) -> V3 { v3(self.x * f, self.y * f, self.z * f) } }
impl AddAssign for V3 { fn add_assign(&mut self, o: V3) { *self = *self + o; } }

/// A rotation.
#[derive(Clone, Copy, Debug)]
pub struct Quat { w: f32, v: V3 }

impl Quat {
    pub const NONE: Quat = Quat { w: 1.0, v: v3(0.0, 0.0, 0.0) };
    pub fn about(axis: V3, degrees: f32) -> Quat {
        let (s, c) = (degrees.to_radians() / 2.0).sin_cos();
        Quat { w: c, v: axis.normalized() * s }
    }
    pub fn inverse(self) -> Quat { Quat { w: self.w, v: self.v * -1.0 } }
    pub fn rotate(self, p: V3) -> V3 {
        let t = self.v.cross(p) * 2.0;
        p + t * self.w + self.v.cross(t)
    }
}
impl Mul for Quat {
    type Output = Quat;
    fn mul(self, o: Quat) -> Quat { Quat { w: self.w * o.w - self.v.dot(o.v), v: o.v * self.w + self.v * o.w + self.v.cross(o.v) } }
}

/// A similarity or affine map: (x, y) -> (a x + c y + e, b x + d y + f)
#[derive(Clone, Copy, Debug)]
pub struct Map { pub a: f64, pub b: f64, pub c: f64, pub d: f64, pub e: f64, pub f: f64 }

impl Map {
    pub const NONE: Map = Map { a: 1.0, b: 0.0, c: 0.0, d: 1.0, e: 0.0, f: 0.0 };
    pub fn of(self, p: P2) -> P2 { p2(self.a * p.x + self.c * p.y + self.e, self.b * p.x + self.d * p.y + self.f) }
    /// First `inner`, then self.
    fn after(self, inner: Map) -> Map {
        let o = self.of(p2(inner.e, inner.f));
        Map {
            a: self.a * inner.a + self.c * inner.b, b: self.b * inner.a + self.d * inner.b,
            c: self.a * inner.c + self.c * inner.d, d: self.b * inner.c + self.d * inner.d, e: o.x, f: o.y,
        }
    }
    pub fn shifted(self, by: P2) -> Map { self.after(Map { e: by.x, f: by.y, ..Map::NONE }) }
    pub fn scaled(self, x: f64, y: f64) -> Map { self.after(Map { a: x, d: y, ..Map::NONE }) }
    pub fn rotated(self, degrees: f64) -> Map {
        let (s, c) = degrees.to_radians().sin_cos();
        self.after(Map { a: c, b: s, c: -s, d: c, e: 0.0, f: 0.0 })
    }
    pub fn zoom(self) -> f64 { (self.a * self.d - self.b * self.c).abs().sqrt() }
}
