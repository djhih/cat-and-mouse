// SPDX-FileCopyrightText: 2026 Cat and Mouse contributors
// SPDX-License-Identifier: GPL-2.0-or-later
//! Decides what the cat does. Pure logic: no timers, time is always passed in (ms, monotonic).
//!
//! The caller reports input (pointer_moved, button_pressed, ...) and calls advance(), which says what to show now and when
//! to ask again. Everything that happens on its own (walking, blinking, falling asleep) is a function of the time.
use crate::art::{CANVAS, FrameSpec, anchor, frame_count, frame_duration_ms, is_looping};
use crate::geom::{P2, p2};
use crate::{Facing, Pose};
use std::f64::consts::PI;

const SMOOTH_TICK_MS: i64 = 16;            // while something moves smoothly: 60 pictures per second

// Following. Speed = PULL * distance + CREEP. The constant part makes the cat arrive exactly, and soon from any distance:
// ln(1 + distance * PULL / CREEP) / PULL is 257 ms for JUMP_TRAIL and 357 ms for MAX_TRAIL. Changing sides after a turn
// follows the same law on the canvas, which takes 168 ms from left to right.
const PULL: f64 = 0.016;                   // per ms
const CREEP: f64 = 0.08;                   // px per ms
const MAX_TRAIL: f64 = 1500.0;             // farther behind than this can only be a jump
const JUMP_TRAIL: f64 = 300.0;             // after a jump the cat runs in from here instead of crossing every monitor
const JUMP_GAP_MS: i64 = 500;              // without events for this long, a far pointer has jumped too
const MAX_STEP_MS: i64 = 100;              // a short compositor stall must not make the cat teleport

// Gait. The distance behind the pointer is also the speed (see above), and a smooth one, so it decides the gait. The cat
// starts to run at about 600 px/s. Two limits, or it would flicker between walking and running.
const RUN_ABOVE: f64 = 32.0;
const WALK_BELOW: f64 = 14.0;
// Ground that one frame covers, in canvas units, as the paws are drawn. At that rate they do not slide. A fast pointer
// would need more steps than the eye can follow, so there is a limit.
const WALK_STEP: f64 = 4.0;
const RUN_STEP: f64 = 8.0;
const MIN_STEP_MS: f64 = 30.0;

// The tail is a weak spring that the speed pulls backwards. It overshoots when the cat stops, and swings twice or so.
const TAIL_RATE: f64 = 0.0135;             // radians per ms: about two swings per second
const TAIL_DAMPING: f64 = 0.26;            // 1 would be no overshoot
const TAIL_STRAIGHT: f64 = 75.0;           // px behind the pointer (so at a speed) from which it is stretched out
const TAIL_STILL: f64 = 0.03;              // less is not visible; then it stops and costs nothing
const SPINNER_MS: i64 = 110;               // per step of the "busy" sign

// Getting up and stopping.
const STAND_UP: f64 = 3.0;                 // px; a trembling hand or desk neither wakes the cat nor makes it walk
// Motion events farther apart than this are separate movements. Getting up and stopping use the same limit, so a very
// slow pointer gives either a steady walk or no walk, never a mix.
const PAUSE_MS: i64 = 200;
const TREMBLE_MS: i64 = 1500;              // a pointer that only trembles for this long has stopped too; any drift is faster
const STAY_IN_BED: f64 = 40.0;             // px; if the pointer goes farther, the cat gets up without a yawn
const BED: (P2, P2) = (p2(20.0, 34.0), p2(76.0, 86.0));   // canvas units; nor does it lie on what the user points at

// Where it looks.
const HEADING_MEMORY: f64 = 16.0;          // px of travel that decide it
const MIN_HEADING: f64 = 5.0;
const TURN_AFTER: f64 = 0.7;               // in sectors of 45 degrees; 0.5 would be no hysteresis

const DRAG_AFTER: f64 = 4.0;               // px; less is the shake of a click

// How long reactions last after the last event. A purr outlasts a slow stroke, or it would stop in between.
const ROLL_MS: i64 = 350;
const MEOW_MS: i64 = 900;
const PURR_MS: i64 = 1800;
const SCROLL_MEMORY_MS: f64 = 100.0;
const CLEARLY_STRONGER: f64 = 1.5;         // of two scroll directions, before a roll turns round

// Shake and petting are both runs of straight strokes that reverse each other. A shake is large and fast. Petting is
// small, or else slow, not much longer than the cat, and even: who reads along short lines returns faster than he reads.
const MIN_LARGE: f64 = 100.0;              // px
const MAX_SMALL: f64 = 75.0;
const MIN_SMALL: f64 = 10.0;
const MAX_PETTING: f64 = 1.5;              // cat sizes
const FAST: f64 = 0.6;                     // px per ms
const TURNED_BACK: f64 = 4.0;              // px; less is noise and does not end a stroke
const MAX_LARGE_MS: i64 = 350;
const MAX_SMALL_MS: i64 = 1400;
const STROKE_PAUSE_MS: i64 = 450;          // a slow hand rests where it turns back
const LARGE_COUNT: i32 = 4;                // strokes in a row that make a gesture
const SMALL_COUNT: i32 = 6;
// Area / length^2. Half a circle has 0.39, half an ellipse of 3:1 has 0.13. Hands shake sloppily, but small loops are also
// what people draw, so those are judged more strictly.
const MAX_LARGE_BULGE: f64 = 0.2;
const MAX_SMALL_BULGE: f64 = 0.17;
const MAX_REVERSAL_DOT: f64 = -0.7;        // cosine between strokes; -1 is an exact reversal

// Rest.
const SIT_AFTER_MS: i64 = 4000;
const BLINK_PAUSE_MS: i64 = 3000;
const DEEP_SLEEP_MS: i64 = 60000;          // after this much sleep the picture stands still and costs nothing at all
const STRETCH_EVERY_MS: i64 = 60000;
const STRETCH_MIN_IDLE_MS: i64 = 2000;

const NEVER: i64 = i64::MAX;

/// Bits of Qt::MouseButton.
pub const LEFT: u32 = 1;
pub const RIGHT: u32 = 2;
pub const MIDDLE: u32 = 4;
const PAW_BUTTONS: u32 = LEFT | RIGHT | MIDDLE;

/// Rolling and purring turn the cat round. They end with a full turn, or it would jump to where it stood before.
fn until_upright(start: i64, end: i64, cycle: i64) -> i64 {
    start + (end - start + cycle - 1) / cycle * cycle
}

fn cycle_ms(pose: Pose) -> i64 {
    i64::from((frame_count(pose) * frame_duration_ms(pose)).max(1))
}

/// Where something that is on its way from one point to another is after some time. Solving the motion exactly makes the
/// path independent of how often this is called.
fn approach(from: P2, to: P2, ms: i64) -> P2 {
    let behind = to - from;
    let distance = behind.length();
    let left = (distance + CREEP / PULL) * (-PULL * ms.min(MAX_STEP_MS) as f64).exp() - CREEP / PULL;
    // It arrives during a long stall.
    if left <= 0.0 || ms > JUMP_GAP_MS { to } else { to - behind * (left / distance) }
}

#[repr(C)]   // comes through the C interface as it is
#[derive(Clone, Copy, Debug)]
pub struct Settings {
    pub size: i32,             // of the canvas, in logical pixels
    pub sleep_after_ms: i32,   // 0 = never
    // Reactions that are switched off are ignored completely.
    pub clicks: bool,
    pub scroll: bool,
    pub shake: bool,
    pub purr: bool,
    pub volume: bool,
    pub busy: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Settings { size: 72, sleep_after_ms: 15000, clicks: true, scroll: true, shake: true, purr: true, volume: true, busy: true }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Output {
    pub picture: FrameSpec,
    pub position: P2,          // logical screen position for the anchor
    pub anchor: P2,            // canvas point that belongs there: that of the facing, eased after a turn
    pub next_tick_ms: Option<i32>,   // call advance() again after this long; None: nothing changes before the next input
}

/// Timed reactions. The order is the priority, highest first; choose() has the complete picture.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Reaction { Click, Shake, Volume, Scroll, Petting, Waking }
const REACTION_COUNT: usize = 6;

#[derive(Clone, Copy, Default)]
struct Act { pose: Pose, start: i64, until: i64 }   // active while now < until

/// What to show, since when, and when to choose again even without input. `still`: hold frame 0 until then.
#[derive(Clone, Copy)]
struct Choice { pose: Pose, start: i64, end: i64, still: bool }

/// One straight stretch of a back-and-forth gesture, from a turning point to the farthest point reached. `area` is the signed
/// area between path and chord: near zero for a wiggle, large for a circle.
#[derive(Clone, Copy, Default)]
struct Stroke { start: P2, far: P2, start_at: i64, far_at: i64, area: f64, far_area: f64 }

#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum StrokeKind { #[default] Other, Small, Large }

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Axis { Vertical, Horizontal }

pub struct Behavior {
    settings: Settings,
    now: i64,                 // time the position was last integrated to
    moved_at: i64,            // last pointer motion
    idle_since: i64,          // end of the last activity, including the reaction to it
    pointer: P2,
    position: P2,
    anchor: P2,

    gait: Pose,               // Idle (at rest), Walk or Run
    steps: f64,               // frames of the walk or run so far
    tail: f64,
    tail_speed: f64,
    rest: P2,                 // the pointer has to leave this spot before the cat gets up
    spot: P2,                 // where the pointer has been, give or take a tremble,
    spot_at: i64,             // since then
    heading: P2,              // movement of the last few pixels
    facing: Facing,

    acts: [Act; REACTION_COUNT],
    loudness: f64,
    scroll: P2,               // recent scrolling, horizontal and vertical
    scrolled_at: i64,
    roll_backwards: bool,
    busy: bool,

    held: u32,                // buttons
    pressed_at: P2,
    drag_since: Option<i64>,

    stroke: Stroke,
    stroke_count: i32,        // consecutive strokes of stroke_kind, each reversing the one before
    stroke_kind: StrokeKind,
    stroke_direction: P2,
    stroke_took: i64,
}

impl Default for Behavior {
    fn default() -> Self {
        Behavior {
            settings: Settings::default(), now: 0, moved_at: 0, idle_since: 0, pointer: P2::ZERO, position: P2::ZERO, anchor: P2::ZERO,
            gait: Pose::Idle, steps: 0.0, tail: 0.0, tail_speed: 0.0, rest: P2::ZERO, spot: P2::ZERO, spot_at: 0, heading: P2::ZERO,
            facing: Facing::Left, acts: [Act::default(); REACTION_COUNT], loudness: 0.5, scroll: P2::ZERO, scrolled_at: 0,
            roll_backwards: false, busy: false, held: 0, pressed_at: P2::ZERO, drag_since: None, stroke: Stroke::default(),
            stroke_count: 0, stroke_kind: StrokeKind::Other, stroke_direction: P2::ZERO, stroke_took: 0,
        }
    }
}

impl Behavior {
    fn act(&mut self, reaction: Reaction) -> &mut Act { &mut self.acts[reaction as usize] }
    fn active(&self, reaction: Reaction, now: i64) -> bool { now < self.acts[reaction as usize].until }

    pub fn set_settings(&mut self, settings: Settings) {
        self.settings = Settings { size: settings.size.max(1), ..settings };
        if !settings.clicks {
            self.drag_since = None;
        }
        let on = [(Reaction::Click, settings.clicks), (Reaction::Shake, settings.shake), (Reaction::Volume, settings.volume),
                  (Reaction::Scroll, settings.scroll), (Reaction::Petting, settings.purr)];
        for (reaction, _) in on.into_iter().filter(|(_, on)| !on) {
            self.act(reaction).until = 0;
        }
    }

    /// Forgets everything but the settings, also held buttons and whether a program is busy.
    pub fn reset(&mut self, pointer: P2, now: i64) {
        *self = Behavior {
            settings: self.settings, now, moved_at: now, spot_at: now, idle_since: now,
            pointer, position: pointer, rest: pointer, spot: pointer, anchor: anchor(Facing::Left),
            ..Behavior::default()
        };
        self.start_stroke(pointer, now);
    }

    /// `warp`: moved by a program, not by hand.
    pub fn pointer_moved(&mut self, pointer: P2, warp: bool, now: i64) {
        self.step(now);
        let from = self.pointer;
        self.pointer = pointer;
        if pointer == from {
            return;
        }
        let moved = pointer - from;
        self.heading = self.heading * (-moved.length() / HEADING_MEMORY).exp() + pointer - from;

        let behind = pointer - self.position;
        let distance = behind.length();
        let jump = distance > JUMP_TRAIL && (warp || distance > MAX_TRAIL || now - self.moved_at > JUMP_GAP_MS);
        if jump {
            self.position = pointer - behind * (JUMP_TRAIL / distance);
        }
        // No gestures while a button is held: selecting text goes back and forth too.
        if warp || jump || self.held != 0 || self.active(Reaction::Shake, now) {
            self.start_stroke(pointer, now);
        } else {
            self.track_stroke(from, now);
        }

        if now - self.moved_at > PAUSE_MS {
            self.rest = from;
        }
        self.moved_at = now;
        if (pointer - self.spot).length() > STAND_UP {
            self.spot = pointer;
            self.spot_at = now;
        }
        if self.gait != Pose::Idle || (pointer - self.rest).length() > STAND_UP {
            self.touch(now);
            if self.gait == Pose::Idle {
                self.gait = Pose::Walk;
                self.steps = 0.0;
            }
        }
        if self.active(Reaction::Waking, now) {
            let at = (pointer - self.body()) / f64::from(self.settings.size) * CANVAS;
            if distance > STAY_IN_BED || (at.x >= BED.0.x && at.x <= BED.1.x && at.y >= BED.0.y && at.y <= BED.1.y) {
                self.act(Reaction::Waking).until = now;
            }
        }
        self.face(now);
        if self.drag_since.is_none() && self.settings.clicks && self.held & PAW_BUTTONS != 0 && (pointer - self.pressed_at).length() > DRAG_AFTER {
            self.drag_since = Some(now);
        }
    }

    pub fn button_pressed(&mut self, button: u32, now: i64) {
        self.step(now);
        self.held |= button;
        self.start_stroke(self.pointer, now);
        if !self.settings.clicks || button & PAW_BUTTONS == 0 {
            return;
        }
        self.pressed_at = self.pointer;
        self.position = self.pointer;   // the paw has to land on what was clicked
        self.anchor = anchor(self.facing);
        // Every press is a new swat. Whatever one-shot it interrupts must not resume half way through afterwards.
        for reaction in [Reaction::Click, Reaction::Shake, Reaction::Scroll, Reaction::Waking] {
            self.act(reaction).until = 0;
        }
        let pose = match button { LEFT => Pose::SwatLeft, RIGHT => Pose::SwatRight, _ => Pose::BothPaws };
        self.begin(Reaction::Click, pose, cycle_ms(pose), now);
    }

    pub fn button_released(&mut self, button: u32, now: i64) {
        self.step(now);
        self.held &= !button;
        if self.drag_since.is_some() && self.held & PAW_BUTTONS == 0 {
            self.drag_since = None;
            self.idle_since = self.idle_since.max(now);
        }
    }

    pub fn scrolled(&mut self, axis: Axis, delta: f64, now: i64) {
        if !self.settings.scroll || delta == 0.0 {
            return;
        }
        // Fingers on a touchpad never move exactly up or down, and each axis arrives as its own event. So the stronger axis
        // decides which way to roll, while turning round on that axis counts at once.
        self.scroll = self.scroll * ((self.scrolled_at - now) as f64 / SCROLL_MEMORY_MS).exp();
        self.scrolled_at = now;
        let sum = if axis == Axis::Vertical { &mut self.scroll.y } else { &mut self.scroll.x };
        *sum = if *sum * delta < 0.0 { 0.0 } else { *sum } + delta;
        let forth = self.scroll.x.max(self.scroll.y).max(0.0);
        let back = (-self.scroll.x).max(-self.scroll.y).max(0.0);
        let rolling = self.active(Reaction::Scroll, now);
        let margin = if rolling { CLEARLY_STRONGER } else { 1.0 };
        let backwards = if self.roll_backwards { forth <= back * margin } else { back > forth * margin };

        let cycle = cycle_ms(Pose::Roll);
        let mut start = if rolling { self.act(Reaction::Scroll).start } else { now };
        if rolling && backwards != self.roll_backwards {
            start = now - (cycle - 1 - (now - start) % cycle);   // mirror the elapsed time: reverse from the frame that is showing
            self.act(Reaction::Scroll).start = start;
        }
        self.roll_backwards = backwards;
        self.begin(Reaction::Scroll, Pose::Roll, until_upright(start, now + ROLL_MS, cycle) - now, now);
    }

    /// 0..1; 0 also means muted.
    pub fn volume_changed(&mut self, fraction: f64, now: i64) {
        if !self.settings.volume {
            return;
        }
        self.loudness = fraction.clamp(0.0, 1.0);
        self.begin(Reaction::Volume, Pose::Meow, MEOW_MS, now);
    }

    pub fn set_busy(&mut self, busy: bool, now: i64) {
        if busy == self.busy {
            return;
        }
        if self.settings.busy {
            self.touch(now);
        }
        self.busy = busy;
    }

    pub fn advance(&mut self, now: i64) -> Output {
        self.step(now);
        if !self.position.near(self.pointer) {   // no turn was possible while it was waking up or swatting
            self.face(now);
        }
        self.update_gait(now);
        let choice = self.choose(now);
        let mut next = choice.end;
        let mut frame = 0;
        let (frames, duration) = (frame_count(choice.pose), i64::from(frame_duration_ms(choice.pose)));
        let moves = matches!(choice.pose, Pose::Walk | Pose::Run);
        if moves {
            frame = self.steps as i32 % frames;
        } else if !choice.still && frames > 1 {
            let index = (now - choice.start) / duration;
            let loops = is_looping(choice.pose);
            let last = i64::from(frames - 1);
            frame = if loops { index % i64::from(frames) } else { index.min(last) } as i32;
            if loops || index < last {
                next = next.min(choice.start + (index + 1) * duration);
            }
            if choice.pose == Pose::Roll && self.roll_backwards {
                frame = frames - 1 - frame;
            }
        }
        let mut spinner = None;   // at rest there is a pose for it
        if self.busy && self.settings.busy && moves {
            spinner = Some((now / SPINNER_MS % 8) as i32);
            next = next.min((now / SPINNER_MS + 1) * SPINNER_MS);
        }
        let moving = self.gait != Pose::Idle || (self.pointer - self.position).length() > 0.0 || !self.anchor.near(anchor(self.facing)) || self.tail != 0.0;
        if moving {
            next = next.min(now + SMOOTH_TICK_MS);
        }
        Output {
            picture: FrameSpec { pose: choice.pose, frame, facing: self.facing, loudness: self.loudness, tail: self.tail, spinner },
            position: self.position, anchor: self.anchor, next_tick_ms: (next != NEVER).then(|| (next - now).max(1) as i32),
        }
    }

    /// Moves the cat towards where the pointer has been since the last call.
    fn step(&mut self, now: i64) {
        // Nobody walks lying down: until the cat is on its feet it stays where it slept.
        let elapsed = (now - self.now.max(self.act(Reaction::Waking).until)).max(0);
        self.now = self.now.max(now);
        let before = self.body();
        let dragging = self.drag_since.is_some();
        self.position = if dragging { self.pointer } else { approach(self.position, self.pointer, elapsed) };
        let goal = anchor(self.facing);
        // While swatting and dragging the paw has to stay on the pointer.
        self.anchor = if dragging || self.active(Reaction::Click, now) { goal } else { approach(self.anchor, goal, elapsed) };
        let ground = (self.body() - before).length() / f64::from(self.settings.size) * CANVAS;
        self.steps += (ground / if self.gait == Pose::Run { RUN_STEP } else { WALK_STEP }).min(elapsed as f64 / MIN_STEP_MS);
        self.swing_tail(elapsed);
    }

    /// A damped oscillation towards the angle that belongs to the present speed, solved exactly like the position.
    fn swing_tail(&mut self, ms: i64) {
        let goal = if self.gait == Pose::Idle || self.drag_since.is_some() { 0.0 } else { ((self.pointer - self.position).length() / TAIL_STRAIGHT).min(1.0) };
        let decay = TAIL_DAMPING * TAIL_RATE;
        let turning = TAIL_RATE * (1.0 - TAIL_DAMPING * TAIL_DAMPING).sqrt();
        let off = self.tail - goal;
        let push = (self.tail_speed + decay * off) / turning;
        let ms = ms as f64;
        let left = (-decay * ms).exp();
        let (s, c) = (turning * ms).sin_cos();
        self.tail = goal + left * (off * c + push * s);
        self.tail_speed = left * ((push * turning - off * decay) * c - (off * turning + push * decay) * s);
        if goal == 0.0 && self.tail.abs() < TAIL_STILL && self.tail_speed.abs() < TAIL_STILL * TAIL_RATE {
            self.tail = 0.0;
            self.tail_speed = 0.0;
        }
        self.tail = self.tail.clamp(-1.0, 1.0);
    }

    /// Top left corner of the canvas on the screen.
    fn body(&self) -> P2 {
        self.position - self.anchor * f64::from(self.settings.size) / CANVAS
    }

    /// Looks in the direction of travel. Being petted or falling over goes left and right quickly, and the cat should not flip
    /// along. While it rests or gets up it does not turn either, nor during a swat, when a turn would not be eased.
    fn face(&mut self, now: i64) {
        if self.heading.length() < MIN_HEADING || self.gait == Pose::Idle || self.active(Reaction::Petting, now) || self.active(Reaction::Shake, now)
            || self.active(Reaction::Waking, now) || (self.active(Reaction::Click, now) && self.drag_since.is_none()) {
            return;
        }
        // Facing counts clockwise from Left in steps of 45 degrees.
        let sector = (-self.heading.y).atan2(-self.heading.x) / (PI / 4.0);
        let off = sector - f64::from(self.facing as i32);
        if (off - 8.0 * (off / 8.0).round_ties_even()).abs() > TURN_AFTER {
            self.facing = Facing::ALL[(sector.round() as i32 + 8) as usize % 8];
        }
    }

    fn start_stroke(&mut self, at: P2, now: i64) {
        self.stroke_count = 0;
        self.stroke = Stroke { start: at, far: at, start_at: now, far_at: now, ..Stroke::default() };
    }

    fn track_stroke(&mut self, from: P2, now: i64) {
        if now - self.moved_at > STROKE_PAUSE_MS {
            self.start_stroke(from, now);
        }
        let (a, b, chord) = (from - self.stroke.start, self.pointer - self.stroke.start, self.stroke.far - self.stroke.start);
        self.stroke.area += (a.x * b.y - a.y * b.x) / 2.0;
        let reach = chord.length();
        if b.length() >= reach {
            self.stroke.far = self.pointer;
            self.stroke.far_at = now;
            self.stroke.far_area = self.stroke.area;
            return;
        }
        if (self.pointer - self.stroke.far).length() < TURNED_BACK {
            return;
        }

        let direction = chord / reach;
        let took = self.stroke.far_at - self.stroke.start_at;
        let bulge = self.stroke.far_area.abs() / (reach * reach);
        let fast = reach > FAST * took as f64;
        let even = took < 2 * self.stroke_took && self.stroke_took < 2 * took;
        let petting = if fast || !even { MAX_SMALL } else { MAX_SMALL.max(MAX_PETTING * f64::from(self.settings.size)) };
        let kind = if fast && reach >= MIN_LARGE && took <= MAX_LARGE_MS && bulge <= MAX_LARGE_BULGE {
            StrokeKind::Large
        } else if reach >= MIN_SMALL && reach <= petting && took <= MAX_SMALL_MS && bulge <= MAX_SMALL_BULGE {
            StrokeKind::Small
        } else {
            StrokeKind::Other
        };
        let continues = kind == self.stroke_kind && direction.dot(self.stroke_direction) < MAX_REVERSAL_DOT;
        self.stroke_count = match kind { StrokeKind::Other => 0, _ if continues => self.stroke_count + 1, _ => 1 };
        self.stroke_kind = kind;
        self.stroke_direction = direction;
        self.stroke_took = took;
        self.stroke = Stroke { start: self.stroke.far, far: self.pointer, start_at: self.stroke.far_at, far_at: now, ..Stroke::default() };

        if kind == StrokeKind::Large && self.stroke_count >= LARGE_COUNT && self.settings.shake {
            self.act(Reaction::Petting).until = 0;
            self.begin(Reaction::Shake, Pose::SpinFall, cycle_ms(Pose::SpinFall), now);
        } else if kind == StrokeKind::Small && self.stroke_count >= SMALL_COUNT && self.settings.purr {
            let start = if self.active(Reaction::Petting, now) { self.act(Reaction::Petting).start } else { now };
            self.begin(Reaction::Petting, Pose::Purr, until_upright(start, now + PURR_MS, cycle_ms(Pose::Purr)) - now, now);
        }
    }

    /// Activity without a reaction of its own.
    fn touch(&mut self, now: i64) {
        let shown = self.choose(now);
        // While it is still about to lie down, getting up would begin with a jump to the sleeping cat.
        if shown.pose == Pose::Sleep || (shown.pose == Pose::LieDown && now - shown.start >= cycle_ms(Pose::LieDown) * 2 / 3) {
            self.begin(Reaction::Waking, Pose::WakeUp, cycle_ms(Pose::WakeUp), now);
        }
        self.idle_since = self.idle_since.max(now);
    }

    /// Starts a reaction, or only extends it if it is still going on.
    fn begin(&mut self, reaction: Reaction, pose: Pose, ms: i64, now: i64) {
        let act = self.act(reaction);
        if now >= act.until {
            act.pose = pose;
            act.start = now;
        }
        act.until = now + ms;
        self.idle_since = self.idle_since.max(now + ms);
    }

    fn update_gait(&mut self, now: i64) {
        if self.gait == Pose::Idle {
            return;
        }
        let distance = (self.pointer - self.position).length();
        let trembles = now - self.spot_at >= TREMBLE_MS && distance <= STAND_UP;
        let gait = if distance > RUN_ABOVE {
            Pose::Run
        } else if self.anchor.near(anchor(self.facing)) && (trembles || (distance == 0.0 && now - self.moved_at >= PAUSE_MS)) {
            Pose::Idle
        } else if distance < WALK_BELOW {
            Pose::Walk
        } else {
            self.gait
        };
        if gait == self.gait {
            return;
        }
        self.gait = gait;
        self.rest = if trembles { self.spot } else { self.pointer };
    }

    /// All priorities, highest first:
    /// drag > click > shake > volume > scroll > petting > waking up > run/walk > busy > asleep > stretch > sit/idle.
    /// Reactions run on their own clocks, so a longer one that was covered for a moment shows again afterwards.
    fn choose(&self, now: i64) -> Choice {
        if let Some(since) = self.drag_since {
            return Choice { pose: Pose::Drag, start: since, end: NEVER, still: false };
        }
        if let Some(act) = self.acts.iter().find(|act| now < act.until) {
            return Choice { pose: act.pose, start: act.start, end: act.until, still: false };
        }
        if self.gait != Pose::Idle {
            return Choice { pose: self.gait, start: 0, end: NEVER, still: false };   // goes by distance instead of time
        }
        if self.busy && self.settings.busy {
            return Choice { pose: Pose::Load, start: 0, end: NEVER, still: false };
        }
        self.choose_idle(now)
    }

    /// Depends on nothing but the time, so even blinks and stretches are reproducible.
    fn choose_idle(&self, now: i64) -> Choice {
        let sleep = if self.settings.sleep_after_ms > 0 { self.idle_since + i64::from(self.settings.sleep_after_ms) } else { NEVER };
        if now >= sleep {
            let down = sleep + cycle_ms(Pose::LieDown);
            let breath = cycle_ms(Pose::Sleep);
            if now < down {
                return Choice { pose: Pose::LieDown, start: sleep, end: down, still: false };
            }
            // Deep sleep begins between two breaths, so nothing jumps.
            let deep = down + (DEEP_SLEEP_MS / breath + 1) * breath;
            return if now < deep { Choice { pose: Pose::Sleep, start: down, end: deep, still: false } } else { Choice { pose: Pose::Sleep, start: deep, end: NEVER, still: true } };
        }
        // Due at fixed times, but only taken when the cat happens to be idle then: that is what makes it rare.
        let stretch = now / STRETCH_EVERY_MS * STRETCH_EVERY_MS;
        let stretched = stretch + cycle_ms(Pose::Stretch);
        if stretch >= self.idle_since + STRETCH_MIN_IDLE_MS && now < stretched && stretched <= sleep {
            return Choice { pose: Pose::Stretch, start: stretch, end: stretched, still: false };
        }

        let sit = self.idle_since + SIT_AFTER_MS;
        let sitting = now >= sit;
        let (pose, since) = if sitting { (Pose::Sit, sit) } else { (Pose::Idle, self.idle_since) };
        // The pose's animation (blink, tail) plays once in a while at slightly irregular times, frame 0 in between.
        let cycle = cycle_ms(pose);
        let period = cycle + BLINK_PAUSE_MS;
        let blink_at = |slot: i64| since + slot * period + 1000 + slot * 977 % 2000;
        let mut slot = (now - since) / period;
        if now >= blink_at(slot) + cycle {
            slot += 1;
        }
        let blink = blink_at(slot);
        let still = now < blink;
        let end = if still { blink } else { blink + cycle };
        Choice { pose, start: blink, end: end.min(if sitting { sleep } else { sit.min(sleep) }).min(stretch + STRETCH_EVERY_MS), still }
    }
}
