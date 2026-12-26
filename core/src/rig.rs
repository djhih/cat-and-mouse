// SPDX-FileCopyrightText: 2026 Cat and Mouse contributors
// SPDX-License-Identifier: GPL-2.0-or-later
//! The poses. Each key pose is a full rig; motion is a formula or a blend between key poses.
use crate::Pose;
use crate::art::frame_count;
use crate::geom::{V3, v3};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Eyes { #[default] Open, Wide, Closed, Happy, Sleepy, Squeeze, Dizzy }

/// Cat-local canvas units: x forward, y towards the cat's left, z up, ground at z = 0.
#[derive(Clone, Copy, Debug)]
pub struct Rig {
    pub hip: V3,
    pub chest: V3,
    pub head: V3,
    pub hip_r: f32,
    pub chest_r: f32,
    pub paw: [V3; 4],      // front left, front right, hind left, hind right
    pub tail: [V3; 3],     // cubic control points; the root sits on the hip
    pub resting: bool,     // the tail lies on the ground, to whichever side it can be seen
    pub nod: f32,          // head angles in degrees: down, sideways
    pub tilt: f32,
    pub roll: f32,         // body around its spine; 180 = on its back
    pub spin: f32,         // 0..1: progress of one full turn on the spot
    pub side: f32,         // 0 looks where the facing says .. 1 seen from the side; lying needs that
    pub ears: f32,         // 0 upright .. 1 flattened
    pub mouth: f32,        // 0 closed .. 1 wide open
    pub reach: [f32; 2],   // front paws: 0 = at paw[i], 1 = at the pointer (or the mouth)
    pub hush: bool,        // reach for the mouth instead of the pointer
    pub eyes: Eyes,
}

impl Default for Rig {
    fn default() -> Rig {
        let o = V3::default();
        Rig {
            hip: o, chest: o, head: o, hip_r: 11.5, chest_r: 11.0, paw: [o; 4], tail: [o; 3], resting: false, nod: 0.0, tilt: 0.0, roll: 0.0,
            spin: 0.0, side: 0.0, ears: 0.0, mouth: 0.0, reach: [0.0; 2], hush: false, eyes: Eyes::Open,
        }
    }
}

fn wave(turns: f32) -> f32 { (std::f32::consts::TAU * turns).sin() }

fn stand() -> Rig {
    Rig {
        hip: v3(-12.0, 0.0, 21.0), chest: v3(10.0, 0.0, 21.5), head: v3(19.0, 0.0, 41.0),
        paw: [v3(12.0, 6.0, 0.0), v3(12.0, -6.0, 0.0), v3(-13.0, 6.5, 0.0), v3(-13.0, -6.5, 0.0)],
        tail: [v3(-34.0, -4.0, 18.0), v3(-24.0, -21.0, 30.0), v3(-31.0, -17.0, 53.0)],
        ..Rig::default()
    }
}

fn sit() -> Rig {
    Rig {
        hip: v3(-7.0, 0.0, 12.5), chest: v3(2.0, 0.0, 25.0), head: v3(7.0, 0.0, 44.0), hip_r: 13.5, chest_r: 10.0,
        paw: [v3(12.0, 4.5, 0.0), v3(12.0, -4.5, 0.0), v3(3.0, 10.0, 0.0), v3(3.0, -10.0, 0.0)],
        tail: [v3(-26.0, 0.0, 1.0), v3(-33.0, 2.0, 1.0), v3(-36.0, 0.0, 5.0)],
        resting: true,
        ..Rig::default()
    }
}

fn loaf() -> Rig {
    Rig {
        hip: v3(-12.0, 0.0, 11.5), chest: v3(8.0, 0.0, 11.5), head: v3(17.0, 0.0, 27.0), hip_r: 12.5, chest_r: 11.0,
        paw: [v3(22.0, 5.0, 0.0), v3(22.0, -5.0, 0.0), v3(-1.0, 11.0, 0.0), v3(-1.0, -11.0, 0.0)],
        tail: [v3(-30.0, -2.0, 3.0), v3(-34.0, -13.0, 3.0), v3(-28.0, -22.0, 12.0)],
        ..Rig::default()
    }
}

/// Curled up, with the tail wrapped around the near side.
fn curl() -> Rig {
    Rig {
        hip: v3(-14.0, 0.0, 13.0), chest: v3(2.0, 0.0, 11.5), head: v3(9.0, 5.0, 14.0), hip_r: 14.0, chest_r: 12.0,
        paw: [v3(8.0, 4.0, -4.0), v3(8.0, -4.0, -4.0), v3(-6.0, 4.0, -4.0), v3(-6.0, -4.0, -4.0)],
        tail: [v3(-37.0, 10.0, 0.0), v3(-18.0, 30.0, 2.0), v3(2.0, 22.0, 2.0)],
        nod: 8.0, tilt: -8.0, eyes: Eyes::Closed, side: 1.0,
        ..Rig::default()
    }
}

/// A ball of fur for rolling; the drawing code turns the finished picture.
fn ball() -> Rig {
    Rig {
        hip: v3(-3.0, 0.0, 19.0), chest: v3(3.0, 0.0, 19.0), head: v3(2.0, 12.0, 27.0), hip_r: 17.5, chest_r: 17.5,
        paw: [v3(9.0, 16.0, 10.0), v3(-3.0, 16.0, 9.0), v3(0.0, 0.0, -4.0), v3(0.0, 0.0, -4.0)],
        tail: [v3(-26.0, 10.0, -2.0), v3(4.0, 22.0, -8.0), v3(20.0, 16.0, 10.0)],
        eyes: Eyes::Happy, side: 1.0,
        ..Rig::default()
    }
}

fn bow() -> Rig {
    Rig {
        hip: v3(-16.0, 0.0, 25.0), chest: v3(3.0, 0.0, 12.5), head: v3(11.0, 0.0, 24.0),
        paw: [v3(23.0, 6.0, 0.0), v3(23.0, -6.0, 0.0), v3(-19.0, 6.5, 0.0), v3(-19.0, -6.5, 0.0)],
        tail: [v3(-31.0, -2.0, 32.0), v3(-20.0, -16.0, 46.0), v3(-31.0, -18.0, 58.0)],
        nod: -14.0, ears: 0.5, eyes: Eyes::Closed,
        ..Rig::default()
    }
}

fn on_back() -> Rig {
    Rig {
        hip: v3(-18.0, 0.0, 12.0), chest: v3(2.0, 0.0, 12.0), head: v3(15.0, 0.0, 17.0), hip_r: 12.5, chest_r: 11.0,
        paw: [v3(4.0, -6.0, 29.0), v3(4.0, 6.0, 29.0), v3(-17.0, -7.0, 30.0), v3(-17.0, 7.0, 30.0)],
        tail: [v3(-32.0, 0.0, 2.0), v3(-36.0, -8.0, 4.0), v3(-31.0, -11.0, 15.0)],
        roll: 180.0, eyes: Eyes::Dizzy,
        ..Rig::default()
    }
}

fn mix(a: Rig, b: Rig, t: f32) -> Rig {
    let blend = |x: V3, y: V3| x + (y - x) * t;
    let level = |x: f32, y: f32| x + (y - x) * t;
    Rig {
        hip: blend(a.hip, b.hip), chest: blend(a.chest, b.chest), head: blend(a.head, b.head),
        hip_r: level(a.hip_r, b.hip_r), chest_r: level(a.chest_r, b.chest_r),
        paw: std::array::from_fn(|i| blend(a.paw[i], b.paw[i])), tail: std::array::from_fn(|i| blend(a.tail[i], b.tail[i])),
        nod: level(a.nod, b.nod), tilt: level(a.tilt, b.tilt), roll: level(a.roll, b.roll), ears: level(a.ears, b.ears), mouth: level(a.mouth, b.mouth),
        ..if t < 0.5 { a } else { b }
    }
}

fn walk(t: f32) -> Rig {
    let mut r = stand();
    let bob = wave(2.0 * t);
    r.hip.z -= bob;
    r.chest.z += bob;
    r.head.z += bob;
    r.nod = 2.0 * bob;
    // The tail swings from upright to curled over the back, its middle ahead of the tip like a whip.
    r.tail[1] += v3(5.0 * wave(t + 0.12), 2.0 * wave(t), 2.0 * wave(t));
    r.tail[2] += v3(4.5 + 7.0 * wave(t), 2.0 * wave(t), -2.0 - 3.0 * wave(t));
    // Diagonal pairs, the hind paw slightly late: half of the cycle on the ground, half swinging forward.
    for (i, paw) in r.paw.iter_mut().enumerate() {
        let phase = (t + if i == 0 || i == 3 { 0.0 } else { 0.5 } + if i > 1 { 0.92 } else { 1.0 }) % 1.0;
        let swing = phase >= 0.5;
        *paw += v3(if swing { -8.0 + 32.0 * (phase - 0.5) } else { 8.0 - 32.0 * phase }, 0.0, if swing { 5.0 * wave(phase - 0.5) } else { 0.0 });
    }
    r
}

/// A bounding gallop: the body folds up with the paws crossing below it, then stretches out flat.
fn run(t: f32) -> Rig {
    let (reach, rock) = (wave(t + 0.25), wave(t));
    let air = 2.0 + 2.0 * reach.abs();
    Rig {
        hip: v3(-13.0 - 4.0 * reach, 0.0, 18.0 + air + 2.5 * rock),
        chest: v3(11.0 + 3.0 * reach, 0.0, 18.0 + air - 2.5 * rock),
        head: v3(21.0 + 3.0 * reach, 0.0, 34.0 + air - 2.5 * rock),
        hip_r: 11.0 - 0.6 * reach, chest_r: 10.5 - 0.6 * reach,
        paw: std::array::from_fn(|i| {
            let front = i < 2;
            let phase = t + if front { 0.0 } else { 0.05 } + if i % 2 == 1 { 0.05 } else { 0.0 };
            let swing = wave(phase + 0.25);
            v3(if front { 13.0 + 15.0 * swing } else { -14.0 - 15.0 * swing }, if i % 2 == 1 { -6.0 } else { 6.0 },
               4.0 + 4.0 * swing.abs() + if front { -3.0 } else { 3.0 } * wave(phase))
        }),
        tail: [v3(-31.0, 0.0, 21.0 + air), v3(-33.0, -4.0, 36.0 - 5.0 * rock), v3(-35.0, -8.0, 46.0 - 7.0 * wave(t - 0.12))],
        ears: 0.6,
        ..stand()
    }
}

/// 0 LeftPaw, 1 RightPaw. Wind-up, contact held for three frames, then back.
fn swat(paw: usize, frame: usize) -> Rig {
    let a = [0.3, 1.0, 1.0, 1.0, 0.45, 0.1][frame];
    let mut r = stand();
    r.chest += v3(3.0 * a, 0.0, -1.5 * a);
    r.head += v3(4.0 * a, 0.0, -3.0 * a);
    r.paw[paw] += v3(6.0, 0.0, if frame == 0 { 18.0 } else { 10.0 * a });
    r.reach[paw] = a;
    r.nod = 6.0 * a;
    r.tail[2] += v3(3.0 * a, -4.0 * a, 2.0 * a);
    r.eyes = Eyes::Wide;
    r
}

fn both_paws(frame: usize) -> Rig {
    let a = [0.0, 0.0, 1.0, 1.0, 1.0, 0.5, 0.1][frame];
    let up = [0.7, 1.0, 0.2, 0.0, 0.0, 0.0, 0.0][frame];
    let mut r = stand();
    r.chest += v3(3.0 * a - 5.0 * up, 0.0, 9.0 * up - 4.0 * a);
    r.head += v3(4.0 * a - 7.0 * up, 0.0, 7.0 * up - 6.0 * a);
    for i in 0..2 {
        r.paw[i] += v3(8.0, if i == 1 { -17.0 } else { 17.0 } * up, 32.0 * up + 6.0 * a * (1.0 - up));
        r.reach[i] = a;
    }
    Rig { nod: 8.0 * a, ears: 0.4 * a, mouth: 0.4 * up, eyes: Eyes::Wide, ..r }
}

fn drag(t: f32) -> Rig {
    let (tug, sway) = (wave(t), wave(t + 0.25));
    let mut r = Rig {
        hip: v3(-12.0 - tug, 0.0, 12.5), chest: v3(-3.0 - 3.0 * tug, 0.0, 22.0), head: v3(-1.0 - 4.5 * tug, 0.0, 40.0 - tug),
        reach: [1.0, 1.0], nod: -8.0 - 5.0 * tug, tilt: 5.0 * sway, ears: 0.8, eyes: Eyes::Squeeze,
        tail: [v3(-30.0, -4.0, 2.0), v3(-36.0, -12.0, 6.0), v3(-34.0, -20.0, 20.0 + 3.0 * tug)],
        ..sit()
    };
    r.paw[2] = v3(4.0, 9.0, 0.0);
    r.paw[3] = v3(4.0, -9.0, 0.0);
    r
}

fn spin_fall(frame: usize) -> Rig {
    const FALL: usize = 9;
    const DOWN: usize = 13;
    const RISE: usize = 22;
    const END: usize = 27;
    let since = |start: usize| frame as f32 - start as f32;
    if frame < FALL {
        let t = frame as f32 / (FALL - 1) as f32;
        return Rig {
            tail: [v3(-31.0, -4.0, 18.0), v3(-20.0, -18.0, 30.0), v3(-25.0, -14.0, 51.0)],
            spin: t, side: t, tilt: 10.0 * wave(2.0 * t), eyes: if frame < 2 { Eyes::Wide } else { Eyes::Dizzy }, ears: 0.3,
            ..stand()
        };
    }
    let mut r;
    if frame < DOWN {
        r = mix(stand(), on_back(), (since(FALL) + 1.0) / (DOWN - FALL) as f32);
        r.eyes = Eyes::Dizzy;
    } else if frame < RISE {
        r = on_back();
        for (i, paw) in r.paw.iter_mut().enumerate() {
            *paw += v3(3.0 * wave(since(DOWN) / 4.5 + i as f32 * 0.3), 0.0, wave(since(DOWN) / 3.0 + i as f32 * 0.4));
        }
        r.tilt = 4.0 * wave(since(DOWN) / 4.5);
    } else if frame < RISE + 3 {
        r = mix(on_back(), loaf(), (since(RISE) + 1.0) / 3.0);
        r.eyes = Eyes::Closed;
    } else {
        r = mix(loaf(), stand(), (since(RISE) - 2.0) / (END - RISE - 2) as f32);
        r.eyes = Eyes::Open;
    }
    r.spin = 1.0;
    r.side = (-since(END) / (END - RISE) as f32).min(1.0);
    r
}

fn wake_up(frame: usize) -> Rig {
    let mut r;
    if frame < 4 {
        r = mix(curl(), loaf(), [0.1, 0.45, 0.85, 1.0][frame]);
        r.eyes = if frame < 1 { Eyes::Closed } else { Eyes::Sleepy };
    } else if frame < 7 {
        r = mix(loaf(), sit(), (frame - 3) as f32 / 3.0);
        r.mouth = if frame == 4 { 0.6 } else { 1.0 };
        r.nod = -10.0;
        r.ears = 0.5;
        r.eyes = Eyes::Closed;
    } else {
        r = mix(sit(), stand(), (frame - 6) as f32 / 3.0);
        r.eyes = if frame == 7 { Eyes::Closed } else { Eyes::Open };
    }
    r.side = 1.0 - frame as f32 / 9.0;
    r
}

fn stretch(frame: usize) -> Rig {
    let mut r = mix(stand(), bow(), [0.35, 0.8, 1.0, 1.06, 1.08, 1.06, 1.0, 0.8, 0.4, 0.0][frame]);
    r.mouth = if frame > 1 && frame < 7 { 0.8 } else { 0.0 };
    r.tail[2].y += 3.0 * wave(frame as f32 / 5.0);
    r.eyes = if frame == 0 || frame > 7 { Eyes::Open } else { Eyes::Closed };
    r
}

fn meow(t: f32, loudness: f32) -> Rig {
    if loudness <= 0.0 {
        return Rig { hush: true, reach: [1.0, 1.0], tilt: 3.0 * wave(t), ears: 0.3, eyes: Eyes::Wide, ..sit() };
    }
    let mut r = mix(stand(), loaf(), 0.3);
    let voice = 0.75 + 0.25 * wave(t);
    r.mouth = (0.45 + 0.55 * loudness) * voice;
    r.nod = -6.0 - 8.0 * loudness * voice;
    r.head += v3(1.0, 0.0, -1.0);
    r.chest.z += voice;
    r.tail[2] += v3(2.0 * wave(t + 0.25), 3.0 * wave(t + 0.25), 0.0);
    r.eyes = Eyes::Closed;
    r
}

fn leftward(pose: Pose, frame: usize, loudness: f32) -> Rig {
    let t = frame as f32 / frame_count(pose) as f32;
    let mut r;
    match pose {
        Pose::Idle => {
            r = stand();
            r.chest_r += 0.4 * wave(t);
            r.head.z += 0.7 * wave(t);
            r.tail[2] += v3(4.0 + 6.0 * wave(t), 4.0 * wave(t), -2.0 * wave(t).abs());
            r.tail[1] += v3(4.0 * wave(t + 0.12), 3.0 * wave(t), 0.0);
            r.eyes = if frame == 8 { Eyes::Closed } else { Eyes::Open };
        }
        Pose::Walk => return walk(t),
        Pose::Run => return run(t),
        Pose::Sit => {
            r = sit();
            r.chest_r += 0.4 * wave(t);
            r.head.z += 0.6 * wave(t);
            r.tail[2] += v3(3.0 * wave(t).abs(), 0.0, 9.0 * wave(t).abs());
            r.tilt = if frame > 8 { 7.0 } else { 0.0 };
            r.eyes = if frame == 5 { Eyes::Closed } else { Eyes::Open };
        }
        Pose::Load => {
            r = sit();
            r.nod = -6.0;
            r.tail[2] += v3(2.0 * wave(t).abs(), 0.0, 7.0 * wave(t).abs());
            r.eyes = if frame == 6 { Eyes::Closed } else { Eyes::Open };
        }
        Pose::LieDown => {
            r = mix(sit(), loaf(), (frame as f32 / 4.0).min(1.0));
            r.eyes = if frame < 3 { Eyes::Open } else if frame < 5 { Eyes::Sleepy } else { Eyes::Closed };
            r.side = frame as f32 / 5.0;
        }
        Pose::Sleep => {
            r = curl();
            r.hip_r += 0.9 * wave(t);
            r.chest_r += 0.6 * wave(t);
            r.head.z += 0.6 * wave(t);
        }
        Pose::WakeUp => return wake_up(frame),
        Pose::SwatLeft => return swat(0, frame),
        Pose::SwatRight => return swat(1, frame),
        Pose::BothPaws => return both_paws(frame),
        Pose::Drag => return drag(t),
        Pose::SpinFall => return spin_fall(frame),
        Pose::Purr => {
            r = walk((4.0 * t) % 1.0);
            let shiver = v3(0.0, if frame % 2 == 1 { 0.6 } else { -0.6 }, 0.0);
            r.head += shiver - v3(0.0, 0.0, 3.0);
            r.chest += shiver;
            r.tilt = 6.0 * wave(2.0 * t);
            r.nod = -5.0;
            r.ears = 0.4;
            r.eyes = Eyes::Happy;
            r.tail = [v3(-32.0, -3.0, 20.0), v3(-28.0, -12.0, 38.0), v3(-26.0 + 4.0 * wave(2.0 * t), -10.0, 55.0)];
            r.spin = t;
        }
        Pose::Stretch => return stretch(frame),
        Pose::Meow => return meow(t, loudness),
        Pose::Roll => return ball(),
    }
    r
}

/// How a standing cat's tail follows its movement: behind it at speed, over the back when it stops short.
fn swing_tail(r: &mut Rig, tail: f32) {
    const BEHIND: [V3; 3] = [v3(-32.0, 0.0, 22.0), v3(-38.0, -3.0, 26.0), v3(-42.0, -5.0, 26.0)];
    const OVER: [V3; 3] = [v3(-34.0, -3.0, 22.0), v3(-31.0, -10.0, 44.0), v3(-14.0, -9.0, 55.0)];
    for (point, goal) in r.tail.iter_mut().zip(if tail > 0.0 { BEHIND } else { OVER }) {
        *point += (goal - *point) * tail.abs();
    }
}

/// `frame` must be within 0..frame_count. `mirror` swaps the cat's left and right, for the rightward facings.
pub fn rig_for(pose: Pose, frame: usize, loudness: f64, tail: f64, mirror: bool) -> Rig {
    // The clicked paw stays the cat's own left or right one, whichever way it looks.
    let pose = match pose {
        Pose::SwatLeft if mirror => Pose::SwatRight,
        Pose::SwatRight if mirror => Pose::SwatLeft,
        other => other,
    };
    let mut r = leftward(pose, frame, loudness as f32);
    match pose {
        Pose::Idle | Pose::Walk | Pose::Run => swing_tail(&mut r, tail as f32),
        Pose::SwatLeft | Pose::SwatRight => swing_tail(&mut r, (tail as f32).min(0.4)),   // the paw keeps the cat close to the pointer
        _ => {}
    }
    if mirror {
        r.paw.swap(0, 1);
        r.paw.swap(2, 3);
        r.reach.swap(0, 1);
        for v in [&mut r.head, &mut r.chest, &mut r.hip].into_iter().chain(&mut r.paw).chain(&mut r.tail) {
            v.y = -v.y;
        }
        r.tilt = -r.tilt;
        r.roll = -r.roll;
    }
    r
}
