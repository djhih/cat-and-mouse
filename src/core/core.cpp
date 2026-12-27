// SPDX-FileCopyrightText: 2026 Cat and Mouse contributors
// SPDX-License-Identifier: GPL-2.0-or-later
#include "core.h"

using namespace Cat;

// The C interface of core/src/lib.rs. False means that the core has failed for good, or that the arguments are impossible.
extern "C" {
CatCore *cat_new();
void cat_free(CatCore *core);
bool cat_set_settings(CatCore *core, Settings settings);
bool cat_reset(CatCore *core, double x, double y, int64_t now);
bool cat_pointer_moved(CatCore *core, double x, double y, bool warp, int64_t now);
bool cat_button(CatCore *core, uint32_t button, bool pressed, int64_t now);
bool cat_scrolled(CatCore *core, bool vertical, double delta, int64_t now);
bool cat_volume_changed(CatCore *core, double fraction, int64_t now);
bool cat_set_busy(CatCore *core, bool busy, int64_t now);
bool cat_advance(CatCore *core, int64_t now, Output *out);
bool cat_render(CatCore *core, Frame frame, Palette palette, uint32_t size, uint32_t *out);   // size x size premultiplied 0xAARRGGBB
bool cat_render_dot(CatCore *core, uint32_t color, uint32_t size, uint32_t *out);
Palette cat_palette(uint32_t coat, uint32_t style);
Timing cat_timing(int32_t pose);
Point cat_anchor(int32_t facing);
}
// Rust sees the same bytes. Whoever changes one of them has to change its counterpart as well.
static_assert(sizeof(Settings) == 16 && sizeof(Frame) == 32 && sizeof(Palette) == 20 && sizeof(Output) == 80 && sizeof(Timing) == 12 && sizeof(Point) == 16);

namespace Cat
{
Palette builtinPalette(Coat coat, Style style) { return cat_palette(uint32_t(coat), uint32_t(style)); }
Timing timing(Pose pose) { return cat_timing(int32_t(pose)); }
QPointF anchor(Facing facing)
{
    const Point at = cat_anchor(int32_t(facing));
    return {at.x, at.y};
}

Actor::Actor() : m_core(cat_new(), &cat_free) {}

void Actor::setSettings(const Settings &settings) { check(cat_set_settings(m_core.get(), settings)); }
void Actor::reset(QPointF pointer, qint64 now) { check(cat_reset(m_core.get(), pointer.x(), pointer.y(), now)); }
void Actor::pointerMoved(QPointF pointer, bool warp, qint64 now) { check(cat_pointer_moved(m_core.get(), pointer.x(), pointer.y(), warp, now)); }
void Actor::buttonPressed(Qt::MouseButton button, qint64 now) { check(cat_button(m_core.get(), button, true, now)); }
void Actor::buttonReleased(Qt::MouseButton button, qint64 now) { check(cat_button(m_core.get(), button, false, now)); }
void Actor::scrolled(Qt::Orientation axis, qreal delta, qint64 now) { check(cat_scrolled(m_core.get(), axis == Qt::Vertical, delta, now)); }
void Actor::volumeChanged(qreal fraction, qint64 now) { check(cat_volume_changed(m_core.get(), fraction, now)); }
void Actor::setBusy(bool busy, qint64 now) { check(cat_set_busy(m_core.get(), busy, now)); }

Output Actor::advance(qint64 now)
{
    Output output;
    check(m_ok && cat_advance(m_core.get(), now, &output));
    return output;
}

// Lets the core paint into a new image, whose rows have no gaps at 32 bits per pixel. Empty if that fails.
template<typename Paint>
static QImage painted(int size, const Paint &paint)
{
    QImage image(size, size, QImage::Format_ARGB32_Premultiplied);
    return !image.isNull() && paint(uint32_t(size), reinterpret_cast<uint32_t *>(image.bits())) ? image : QImage();
}
QImage Actor::render(const Frame &frame, const Palette &palette, int pixels)
{
    const QImage image = painted(pixels, [&](uint32_t size, uint32_t *out) { return m_ok && cat_render(m_core.get(), frame, palette, size, out); });
    check(!image.isNull());
    return image;
}
QImage Actor::renderDot(int pixels, const QColor &color)
{
    const QImage image = painted(pixels, [&](uint32_t size, uint32_t *out) { return m_ok && cat_render_dot(m_core.get(), color.rgb(), size, out); });
    check(!image.isNull());
    return image;
}
}
