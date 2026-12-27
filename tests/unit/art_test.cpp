// SPDX-FileCopyrightText: 2026 Cat and Mouse contributors
// SPDX-License-Identifier: GPL-2.0-or-later
#include "../../src/core/core.h"
#include <QElapsedTimer>
#include <QTest>
#include <algorithm>
#include <climits>
#include <cmath>

using namespace Cat;

static constexpr qreal Scale = 1;

static Style style;   // that of all pictures here, see main()
static Palette palette(Coat coat) { return builtinPalette(coat, style); }
static int frameCount(Pose pose) { return timing(pose).frames; }
static QImage draw(const Frame &frame, const Palette &palette, qreal scale) { return Actor().render(frame, palette, qRound(Canvas * scale)); }

static bool isSwat(Pose pose) { return pose == Pose::SwatLeft || pose == Pose::SwatRight || pose == Pose::BothPaws; }

static QByteArray label(const Frame &s)
{
    return QByteArray("pose ") + QByteArray::number(int(s.pose)) + " frame " + QByteArray::number(s.frame) + " facing "
        + QByteArray::number(int(s.facing)) + " loudness " + QByteArray::number(s.loudness);
}

// Every distinct picture; Meow also at its quietest and loudest.
template<typename F>
static void forEachFrame(F &&check)
{
    for (int pose = 0; pose < PoseCount; ++pose)
        for (int facing = 0; facing < FacingCount; ++facing)
            for (int frame = 0; frame < frameCount(Pose(pose)); ++frame)
                for (qreal loudness : Pose(pose) == Pose::Meow ? QList<qreal>{0, 0.01, 0.5, 1} : QList<qreal>{0.5})
                    check(Frame{.pose = Pose(pose), .frame = frame, .facing = Facing(facing), .loudness = loudness});
}

// Strongest alpha within radius canvas units of the anchor.
static int alphaNearAnchor(const QImage &image, Facing facing, qreal radius)
{
    const QPointF centre = anchor(facing) * Scale;
    int most = 0;
    for (int y = 0; y < image.height(); ++y)
        for (int x = 0; x < image.width(); ++x)
            if (std::hypot(x + 0.5 - centre.x(), y + 0.5 - centre.y()) <= radius * Scale)
                most = std::max(most, qAlpha(image.pixel(x, y)));
    return most;
}

class ArtTest : public QObject
{
    Q_OBJECT
private Q_SLOTS:
    void timing()
    {
        for (int pose = 0; pose < PoseCount; ++pose) {
            QVERIFY(Cat::timing(Pose(pose)).frames > 1);
            QVERIFY(Cat::timing(Pose(pose)).ms >= 16);
        }
        for (Pose pose : {Pose::Idle, Pose::Walk, Pose::Run, Pose::Sit, Pose::Load, Pose::Sleep, Pose::Drag, Pose::Purr, Pose::Meow, Pose::Roll})
            QVERIFY(Cat::timing(pose).loops);
        for (Pose pose : {Pose::LieDown, Pose::WakeUp, Pose::SwatLeft, Pose::SwatRight, Pose::BothPaws, Pose::SpinFall, Pose::Stretch})
            QVERIFY(!Cat::timing(pose).loops);
    }

    void size()
    {
        for (qreal scale : {0.42, 0.75, 1.0, 1.875, 3.3}) {
            const QImage image = draw({}, palette(Coat::Calico), scale);
            QCOMPARE(image.size(), QSize(Canvas, Canvas) * scale);
            QCOMPARE(image.devicePixelRatio(), 1.0);
        }
    }

    // A cat fills at least a tenth of its canvas, and none of it may be cut off by the edge.
    void complete()
    {
        forEachFrame([](const Frame &spec) {
            const QImage image = draw(spec, palette(Coat::Calico), Scale);
            int solid = 0, edge = 0;
            for (int y = 0; y < image.height(); ++y) {
                for (int x = 0; x < image.width(); ++x) {
                    const int alpha = qAlpha(image.pixel(x, y));
                    solid += alpha > 200;
                    if (x == 0 || y == 0 || x == image.width() - 1 || y == image.height() - 1)
                        edge = std::max(edge, alpha);
                }
            }
            QVERIFY2(solid > image.width() * image.height() / 10, "blank: " + label(spec));
            QVERIFY2(edge == 0, "clipped: " + label(spec));
        });
    }

    void palettes()
    {
        const Palette custom{0x00ff00, 0x0000ff, 0xff0000, 0x000000, style};
        QList<Palette> all{custom};
        for (Coat coat : {Coat::Calico, Coat::Black, Coat::Orange, Coat::Gray, Coat::Siamese, Coat::White})
            all << palette(coat);
        QCOMPARE(palette(Coat::Custom), palette(Coat::Calico));
        for (int pose = 0; pose < PoseCount; ++pose) {
            for (int facing = 0; facing < FacingCount; ++facing) {
                QList<QImage> seen;
                for (const Palette &look : all) {
                    const Frame spec{Pose(pose), 1, Facing(facing)};
                    const QImage image = draw(spec, look, Scale);
                    int fur = 0;
                    for (int y = 0; y < image.height(); ++y)
                        for (int x = 0; x < image.width(); ++x)
                            fur += image.pixelColor(x, y) == QColor(look.fur);
                    QVERIFY2(fur > 300, "no fur: " + label(spec));
                    QVERIFY2(!seen.contains(image), "palettes look alike: " + label(spec));
                    seen << image;
                }
            }
        }
    }

    // Every style can be told from all others, also where it differs only in the face.
    void styles()
    {
        for (int other = 0; other < StyleCount; ++other)
            for (Coat coat : {Coat::Calico, Coat::Black})
                for (Pose pose : {Pose::Idle, Pose::Walk, Pose::Run})   // with open eyes
                    QCOMPARE(draw({.pose = pose}, palette(coat), Scale) == draw({.pose = pose}, builtinPalette(coat, Style(other)), Scale), Style(other) == style);
        Palette unknown = palette(Coat::Black);
        unknown.style = Style(99);   // as from a newer version
        QVERIFY(!draw({}, unknown, Scale).isNull());
    }

    // Stickers have a light rim for dark desktops and around it a faint dark edge for light ones.
    void stickerEdges()
    {
        if (style == Style::Inked)
            return;
        for (int id = 0; id < int(Coat::Custom); ++id) {
            const QImage image = draw({}, palette(Coat(id)), Scale);
            int rim = 0, edge = 0;
            for (int y = 0; y < image.height(); ++y) {
                for (int x = 0; x < image.width(); ++x) {
                    const QColor c = image.pixelColor(x, y);
                    rim += c == QColor(palette(Coat(id)).outline);
                    edge += c.alpha() > 25 && c.alpha() < 160 && c.lightness() < 80;
                }
            }
            QVERIFY2(rim > 150 && edge > 100, QByteArray::number(id) + ": " + QByteArray::number(rim) + ", " + QByteArray::number(edge));
        }
    }

    // The outline must stand out from both the fur and, for dark coats, a dark desktop.
    void outlineContrast()
    {
        if (style != Style::Inked)
            return;
        const auto luminance = [](const QColor &c) {
            const auto linear = [](float v) { return v <= 0.04045f ? v / 12.92f : std::pow((v + 0.055f) / 1.055f, 2.4f); };
            return 0.2126f * linear(c.redF()) + 0.7152f * linear(c.greenF()) + 0.0722f * linear(c.blueF());
        };
        const auto contrast = [&](const QColor &a, const QColor &b) {
            const auto [low, high] = std::minmax({luminance(a), luminance(b)});
            return (high + 0.05f) / (low + 0.05f);
        };
        for (int id = 0; id < int(Coat::Custom); ++id) {
            const Palette p = palette(Coat(id));
            QVERIFY(contrast(QColor(p.fur), QColor(p.outline)) > 3);
            for (const QColor &desktop : {QColor(0x1d, 0x1f, 0x26), QColor(0xf4, 0xf4, 0xf6)})
                QVERIFY(std::max(contrast(QColor(p.fur), desktop), contrast(QColor(p.outline), desktop)) > 3);
        }
    }

    // Custom palettes keep the default outline, which must not disappear on black fur.
    void darkCustomCoat()
    {
        Palette black = palette(Coat::Custom);
        black.fur = black.patch = 0;
        const QImage image = draw({Pose::Sit, 0, Facing::Down}, black, Scale);
        int light = 0;
        for (int y = 0; y < image.height(); ++y)
            for (int x = 0; x < image.width(); ++x)
                light += qGray(image.pixel(x, y)) > 100;
        QVERIFY2(light > 300, QByteArray::number(light));
    }

    // Left and right are mirror images, except for the coat and the light in the eyes.
    void rightMirrorsLeft()
    {
        for (int pose = 0; pose < PoseCount; ++pose) {
            // Text is never mirrored, and the paw that is clicked stays the same one.
            if (Pose(pose) == Pose::Meow || Pose(pose) == Pose::Sleep || Pose(pose) == Pose::Load || Pose(pose) == Pose::SwatLeft || Pose(pose) == Pose::SwatRight)
                continue;
            const QImage left = draw({Pose(pose), 2, Facing::Left}, palette(Coat::Calico), Scale);
            const QImage right = draw({Pose(pose), 2, Facing::Right}, palette(Coat::Calico), Scale).flipped(Qt::Horizontal);
            int different = 0;
            for (int y = 0; y < left.height(); ++y)
                for (int x = 0; x < left.width(); ++x)
                    different += std::abs(qAlpha(left.pixel(x, y)) - qAlpha(right.pixel(x, y))) > 40;
            QVERIFY2(different < 40, "pose " + QByteArray::number(pose) + ": " + QByteArray::number(different));
        }
    }

    // A cat that lies down turns until it is seen from the side, as it is while asleep, and turns back while getting up.
    void turnsForLying()
    {
        // Pixels that belong to only one of two cats.
        const auto apart = [](Pose a, int frame, Pose b, int other, Facing facing) {
            const QImage one = draw({a, frame, facing}, palette(Coat::Calico), Scale), two = draw({b, other, facing}, palette(Coat::Calico), Scale);
            int different = 0;
            for (int y = 0; y < one.height(); ++y)
                for (int x = 0; x < one.width(); ++x)
                    different += (qAlpha(one.pixel(x, y)) > 128) != (qAlpha(two.pixel(x, y)) > 128);
            return different;
        };
        const int last = frameCount(Pose::LieDown) - 1, up = frameCount(Pose::WakeUp) - 1, fallen = frameCount(Pose::SpinFall) - 1;
        for (int i = 0; i < FacingCount; ++i) {
            const Facing facing = Facing(i);
            // The left cat never has to turn, so its change of pose is the measure for all others.
            for (const auto &[a, frame, b, other] : {std::tuple{Pose::Sit, 0, Pose::LieDown, 0}, {Pose::LieDown, last, Pose::Sleep, 0},
                                                     {Pose::Sleep, 0, Pose::WakeUp, 0}, {Pose::WakeUp, up, Pose::Idle, 0},
                                                     {Pose::SpinFall, fallen, Pose::Idle, 0}}) {
                const int jump = apart(a, frame, b, other, facing), usual = apart(a, frame, b, other, Facing::Left);
                QVERIFY2(jump <= usual + 250, label({a, frame, facing}) + ": " + QByteArray::number(jump) + " instead of " + QByteArray::number(usual));
            }
        }
    }

    // At any speed and in any phase of the swing, and with the sign that a program is busy.
    void tailAndSpinner()
    {
        for (Pose pose : {Pose::Idle, Pose::Walk, Pose::Run, Pose::SwatLeft, Pose::SwatRight}) {
            for (int facing = 0; facing < FacingCount; ++facing) {
                QList<QImage> seen;
                for (qreal tail : {-1.0, -0.5, 0.0, 0.5, 1.0}) {
                    for (int frame = 0; frame < frameCount(pose); ++frame) {
                        const Frame spec{.pose = pose, .frame = frame, .facing = Facing(facing), .tail = tail};
                        const QImage image = draw(spec, palette(Coat::Calico), Scale);
                        int edge = 0;
                        for (int i = 0; i < image.width(); ++i)
                            for (QPoint p : {QPoint(i, 0), QPoint(i, image.height() - 1), QPoint(0, i), QPoint(image.width() - 1, i)})
                                edge = std::max(edge, qAlpha(image.pixel(p)));
                        QVERIFY2(edge == 0, "tail " + QByteArray::number(tail) + " clipped: " + label(spec));
                        // Only a resting or slow cat has the pointer in front of its nose.
                        if ((pose == Pose::Idle || pose == Pose::Walk) && std::abs(tail) < 0.6)
                            QVERIFY2(alphaNearAnchor(image, spec.facing, 3.5) == 0, "covered: " + label(spec));
                        if (frame == 0 && !isSwat(pose)) {
                            QVERIFY2(!seen.contains(image), "no difference: " + label(spec));
                            seen << image;
                        }
                    }
                }
                QVERIFY(draw({.pose = pose, .facing = Facing(facing), .spinner = 0}, palette(Coat::Calico), Scale)
                        != draw({.pose = pose, .facing = Facing(facing), .spinner = 1}, palette(Coat::Calico), Scale));
            }
        }
        for (qreal tail : {-9.0, 9.0, qQNaN()})
            QVERIFY(!draw({.pose = Pose::Run, .tail = tail}, palette(Coat::Calico), Scale).isNull());
    }

    void dot()
    {
        for (int diameter : {5, 9, 51}) {
            const QImage image = Actor().renderDot(diameter, Qt::red);
            QCOMPARE(image.size(), QSize(diameter, diameter));
            QCOMPARE(image.pixelColor(diameter / 2, diameter / 2), QColor(Qt::red));
        }
    }

    void anchorPosition()
    {
        for (int facing = 0; facing < FacingCount; ++facing)
            QVERIFY(QRectF(4, 4, Canvas - 8, Canvas - 8).contains(anchor(Facing(facing))));
        const auto mirrored = [](Facing a, Facing b) { return anchor(a) == QPointF(Canvas - anchor(b).x(), anchor(b).y()); };
        QVERIFY(mirrored(Facing::Left, Facing::Right));
        QVERIFY(mirrored(Facing::UpLeft, Facing::UpRight));
        QVERIFY(mirrored(Facing::DownLeft, Facing::DownRight));
    }

    void anchorStaysVisible()
    {
        forEachFrame([](const Frame &spec) {
            if (isSwat(spec.pose) || spec.pose == Pose::Drag)
                return;
            const int alpha = alphaNearAnchor(draw(spec, palette(Coat::Calico), Scale), spec.facing, 3.5);
            QVERIFY2(alpha == 0, "covered: " + label(spec));
        });
    }

    void pawsLandOnAnchor()
    {
        for (int facing = 0; facing < FacingCount; ++facing) {
            for (Pose pose : {Pose::SwatLeft, Pose::SwatRight, Pose::BothPaws, Pose::Drag}) {
                int contact = 0;
                for (int frame = 0; frame < frameCount(pose); ++frame) {
                    const Frame spec{pose, frame, Facing(facing)};
                    const QImage image = draw(spec, palette(Coat::Calico), Scale);
                    contact += qAlpha(image.pixel((anchor(spec.facing) * Scale).toPoint())) == 255;
                }
                QVERIFY2(contact >= (pose == Pose::Drag ? frameCount(pose) : 3), label({pose, contact, Facing(facing)}));
            }
        }
    }

    void loopsMove()
    {
        for (int pose = 0; pose < PoseCount; ++pose) {
            if (!Cat::timing(Pose(pose)).loops)
                continue;
            for (int facing = 0; facing < FacingCount; ++facing) {
                const int count = frameCount(Pose(pose));
                for (int frame = 0; frame < count; ++frame) {
                    const Frame now{Pose(pose), frame, Facing(facing)}, next{Pose(pose), frame + 1, Facing(facing)};
                    QVERIFY2(draw(now, palette(Coat::Calico), Scale) != draw(next, palette(Coat::Calico), Scale), label(now));
                }
            }
        }
    }

    void frameNumbersAreSafe()
    {
        const Palette calico = palette(Coat::Calico);
        for (int pose = 0; pose < PoseCount; ++pose) {
            const Pose p = Pose(pose);
            const int count = frameCount(p);
            const auto at = [&](int frame) { return draw({p, frame, Facing::Left}, calico, Scale); };
            if (Cat::timing(p).loops) {
                QCOMPARE(at(count), at(0));
                QCOMPARE(at(-1), at(count - 1));
                QCOMPARE(at(5 * count + 1), at(1));
            } else {
                QCOMPARE(at(count), at(count - 1));
                QCOMPARE(at(-1), at(0));
                QCOMPARE(at(INT_MAX), at(count - 1));
            }
            QVERIFY(!at(INT_MIN).isNull());
            QVERIFY(!at(INT_MAX).isNull());
        }
        for (qreal loudness : {-1.0, 7.0, qQNaN()})
            QVERIFY(!draw({.pose = Pose::Meow, .loudness = loudness}, calico, Scale).isNull());
        QVERIFY(draw({}, calico, 0).isNull());
    }

    void speed()
    {
        const Palette orange = palette(Coat::Orange);   // stripes cost the most
        QElapsedTimer timer;
        for (int pose = 0; pose < PoseCount; ++pose) {
            double fastest = 1e9;   // of the directions, because other programs may take their share of the time
            for (int facing = 0; facing < FacingCount; ++facing) {
                timer.start();
                for (int frame = 0; frame < frameCount(Pose(pose)); ++frame)
                    draw({Pose(pose), frame, Facing(facing)}, orange, 2);
                fastest = std::min(fastest, timer.nsecsElapsed() / 1e6 / frameCount(Pose(pose)));
            }
            QVERIFY2(fastest < 4, "pose " + QByteArray::number(pose) + ": " + QByteArray::number(fastest) + " ms");
        }
    }
};

int main(int argc, char **argv)
{
    QCoreApplication app(argc, argv);
    style = Style(qEnvironmentVariableIntValue("STYLE"));   // ctest runs all of them, next to each other
    ArtTest test;
    return QTest::qExec(&test, argc, argv);
}
#include "art_test.moc"
