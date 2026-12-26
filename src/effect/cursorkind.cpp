// SPDX-FileCopyrightText: 2026 Cat and Mouse contributors
// SPDX-License-Identifier: GPL-2.0-or-later
#include "cursorkind.h"
#include "core/graphicsbufferview.h"
#include "cursor.h"
#include "cursorsource.h"
#include "pointer_input.h"
#include "wayland/surface.h"
#include <cstdlib>

namespace KWin
{
static CursorKind kindOfShape(const QByteArray &name)
{
    if (name == "default") {
        return CursorKind::Arrow;
    }
    return name == "wait" || name == "progress" ? CursorKind::Busy : CursorKind::Special;
}

// Larger pictures are not looked at, because this runs in the compositor and a program can send any size. The largest
// themes at a scale of 3 stay below it.
static constexpr int MaxPicture = 512;   // px

// The visible part of a cursor image at one fixed size, so that a picture can be recognised at any scale and with
// any margin. Null if nothing is visible.
static QImage thumbnail(const QImage &source)
{
    const QImage image = source.convertToFormat(QImage::Format_ARGB32_Premultiplied);
    QRect visible;
    for (int y = 0; y < image.height(); ++y) {
        const auto *line = reinterpret_cast<const QRgb *>(image.constScanLine(y));
        for (int x = 0; x < image.width(); ++x) {
            if (qAlpha(line[x]) > 32) {
                visible |= QRect(x, y, 1, 1);
            }
        }
    }
    return visible.isEmpty() ? QImage() : image.copy(visible).scaled(16, 16, Qt::IgnoreAspectRatio, Qt::SmoothTransformation);
}

// 0 for equal thumbnails, 1 for pictures without anything in common.
static qreal difference(const QImage &a, const QImage &b)
{
    const uchar *left = a.constBits(), *right = b.constBits();
    int sum = 0, total = 1;
    for (qsizetype i = 0; i < qMin(a.sizeInBytes(), b.sizeInBytes()); ++i) {
        sum += std::abs(left[i] - right[i]);
        total += left[i] + right[i];
    }
    return qreal(sum) / total;
}

// All common shapes, not just arrow and busy ones: many are an arrow or a circle with a small difference, and only the
// comparison with all of them tells which one is meant.
static QList<CursorClassifier::Known> knownPictures(const CursorTheme &theme)
{
    QList<CursorClassifier::Known> pictures;
    for (const char *name : {"default", "progress", "wait", "context-menu", "help", "pointer", "cell", "crosshair", "text", "alias",
                             "copy", "move", "no-drop", "not-allowed", "grab", "grabbing", "all-scroll", "zoom-in", "zoom-out",
                             "ew-resize", "ns-resize", "nesw-resize", "nwse-resize", "col-resize", "row-resize", "up-arrow"}) {
        // KWin has the same fallback for themes that only know the older names.
        QList<CursorSprite> sprites = theme.shape(name);
        for (const QByteArray &alternative : CursorShape::alternatives(name)) {
            if (!sprites.isEmpty()) {
                break;
            }
            sprites = theme.shape(alternative);
        }
        for (const CursorSprite &sprite : std::as_const(sprites)) {
            pictures.append({kindOfShape(name), thumbnail(sprite.data())});
        }
    }
    return pictures;
}

CursorKind CursorClassifier::classify(const CursorSource *source)
{
    if (!source || source->isBlank()) {
        return CursorKind::Blank;
    }
    if (const auto *shape = qobject_cast<const ShapeCursorSource *>(source)) {
        return kindOfShape(shape->shape());
    }
    // Xwayland and older toolkits send a picture instead of a name. Find out what it shows by comparing it with the
    // theme. These programs also hide the pointer with a fully transparent picture, which is not "blank" to KWin.
    const auto *client = qobject_cast<const SurfaceCursorSource *>(source);
    GraphicsBuffer *buffer = client && client->surface() ? client->surface()->buffer() : nullptr;
    if (!buffer || !buffer->shmAttributes()) {
        return CursorKind::Special;
    }
    if (const QSize size = buffer->size(); size.width() > MaxPicture || size.height() > MaxPicture) {
        return CursorKind::Special;
    }
    const GraphicsBufferView view(buffer);
    if (view.isNull()) {
        return CursorKind::Special;
    }
    const QImage picture = thumbnail(*view.image());
    if (picture.isNull()) {
        return CursorKind::Blank;
    }
    // Reading a theme takes a few ms, or a tenth of a second for very large cursors. KWin makes a new object for every change
    // of the screens, so compare what matters instead.
    const CursorTheme theme = input()->pointer()->cursorTheme();
    if (m_theme.name() != theme.name() || m_theme.size() != theme.size() || m_theme.devicePixelRatio() != theme.devicePixelRatio()) {
        m_theme = theme;
        m_known = knownPictures(theme);
    }
    // The same picture at another size or scale was found to differ by up to 0.21 in Breeze and Adwaita. A picture that is
    // not from the theme at all is farther away from everything.
    qreal closest = 0.25;
    CursorKind kind = CursorKind::Special;
    for (const Known &known : std::as_const(m_known)) {
        if (const qreal distance = difference(picture, known.thumbnail); distance < closest) {
            closest = distance;
            kind = known.kind;
        }
    }
    return kind;
}
}
