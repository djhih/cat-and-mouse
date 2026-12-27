// SPDX-FileCopyrightText: 2026 Cat and Mouse contributors
// SPDX-License-Identifier: GPL-2.0-or-later
#pragma once
// The cat itself, what it does and how it looks, is written in Rust (../../core) and shared by all platforms. This is its
// face for Qt. If the core ever fails, it stays failed: calls do nothing, pictures are empty, and failed() says so.
#include <QColor>
#include <QImage>
#include <QPointF>
#include <memory>

struct CatCore;

namespace Cat
{
// Everything is drawn on a Canvas x Canvas logical square.
inline constexpr int Canvas = 96;
// Larger pictures are refused, which counts as a failure.
inline constexpr int MaxPixels = 1300;

// The types from here to Point are passed to the core as they are, so they have to match core/src/lib.rs.
enum class Pose : int32_t {
    Idle, Walk, Run, Sit, Load, LieDown, Sleep, WakeUp,
    SwatLeft, SwatRight, BothPaws, Drag, SpinFall, Purr, Stretch, Meow, Roll,
};
inline constexpr int PoseCount = 17;

// Direction the cat looks at on screen. Down faces the viewer, Up shows its back.
enum class Facing : int32_t { Left, UpLeft, Up, UpRight, Right, DownRight, Down, DownLeft };
inline constexpr int FacingCount = 8;

// The order of both matches catandmouse.kcfg.
enum class Coat : uint32_t { Calico, Black, Orange, Gray, Siamese, White, Custom };
enum class Style : uint32_t {
    Sticker,    // cut out with a light rim
    Inked,      // dark outlines around every part, no rim
    Matte,      // a sticker without the light in its eyes
    Shadow,     // and without a nose
};
inline constexpr int StyleCount = 4;

struct Settings {
    int32_t size = 72;              // of the canvas, in logical pixels
    int32_t sleepAfterMs = 15000;   // idle -> lie down -> sleep; 0 = never
    bool clicks = true, scroll = true, shake = true, purr = true, volume = true, busy = true;
};

struct Frame {
    Pose pose = Pose::Idle;
    int32_t frame = 0;              // any value; wrapped (looping) or clamped (one-shot) internally
    Facing facing = Facing::Left;
    int32_t spinner = -1;           // 0..7: also show that a program is busy, at this step of the animation; Load does by itself
    double loudness = 0.5;          // 0..1, only used by Meow: size of the speech bubble
    double tail = 0;                // -1..1: 0 as the pose has it, 1 streaming out behind, -1 swung forward over the back
};

// Colours are 0xRRGGBB, alpha is ignored. outline is the rim of all styles but Inked.
struct Palette {
    QRgb fur = 0, patch = 0, eye = 0, outline = 0;
    Style style = Style::Sticker;
    bool operator==(const Palette &) const = default;
};

struct Output {
    Frame picture;
    quint64 key = 0;                // equal keys mean equal pictures, as long as palette and size stay the same
    double x = 0, y = 0;            // logical screen position for the anchor
    double anchorX = 0, anchorY = 0;   // canvas point that belongs there: that of the facing, eased after a turn
    int32_t nextTickMs = -1;        // call advance() again after this long; -1 = nothing changes until new input
    QPointF position() const { return {x, y}; }
    QPointF anchor() const { return {anchorX, anchorY}; }
};

struct Timing { int32_t frames, ms; bool loops; };   // poses that do not loop play once and hold their last frame
struct Point { double x, y; };

Palette builtinPalette(Coat coat, Style style);   // Custom returns Calico
Timing timing(Pose pose);

// Canvas point that sits exactly on the pointer hotspot. The paws of the swat poses and of Drag land here,
// and no other pose may cover the hotspot, so users can see what they are pointing at.
QPointF anchor(Facing facing);

// One living cat: decides what it does and draws it. Times are monotonic ms. For one thread.
class Actor
{
public:
    Actor();
    Actor(const Actor &) = delete;   // a copy would share the core, but not learn of its failure
    void setSettings(const Settings &settings);
    void reset(QPointF pointer, qint64 now);   // forgets everything but settings and pictures, also held buttons and busy

    void pointerMoved(QPointF pointer, bool warp, qint64 now);
    void buttonPressed(Qt::MouseButton button, qint64 now);
    void buttonReleased(Qt::MouseButton button, qint64 now);
    void scrolled(Qt::Orientation axis, qreal delta, qint64 now);
    void volumeChanged(qreal fraction, qint64 now);   // 0..1; 0 also means muted
    void setBusy(bool busy, qint64 now);
    Output advance(qint64 now);

    // Square, in physical pixels. Pictures used lately are not drawn again.
    QImage render(const Frame &frame, const Palette &palette, int pixels);
    // The marker at the pointer hotspot: a dot with a light ring.
    QImage renderDot(int pixels, const QColor &color);

    bool failed() const { return !m_ok; }

private:
    void check(bool ok) { m_ok = m_ok && ok; }
    const std::shared_ptr<CatCore> m_core;
    bool m_ok = m_core != nullptr;
};
}
