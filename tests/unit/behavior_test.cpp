// SPDX-FileCopyrightText: 2026 Cat and Mouse contributors
// SPDX-License-Identifier: GPL-2.0-or-later
// All time is simulated. Nothing here depends on the actual frame counts of the artwork.
#include "../../src/core/core.h"
#include <QRandomGenerator>
#include <QTest>
#include <cmath>
#include <functional>

using namespace Cat;

namespace
{
// Just after a stretch slot (one per minute), so stretches only happen in tests that wait for them.
constexpr qint64 Start = 100 * 60000 + 5000;

qreal dist(QPointF a, QPointF b) { return std::hypot(a.x() - b.x(), a.y() - b.y()); }
int frameCount(Pose pose) { return timing(pose).frames; }
int frameDurationMs(Pose pose) { return timing(pose).ms; }
int cycleMs(Pose pose) { return frameCount(pose) * frameDurationMs(pose); }
QPointF polar(qreal radius, qreal degrees) { return {radius * std::cos(qDegreesToRadians(degrees)), radius * std::sin(qDegreesToRadians(degrees))}; }

// Plays the part of the effect: forwards input and calls advance() after input and whenever it was asked to.
struct Sim {
    Actor cat;
    qint64 now = Start;
    QPointF pointer{1000, 1000};
    Output out;
    qint64 due = Start;
    int fixedTick = 0;         // > 0: ignore nextTickMs and input, call advance() at this rate
    int calls = 0, turns = 0;  // calls of advance(), changes of facing
    int restarts = 0;          // times that a pose began again before it was through
    QList<Pose> poses;         // every change of pose, in order

    explicit Sim(const Settings &settings = {})
    {
        cat.setSettings(settings);
        cat.reset(pointer, now);
        look();
    }
    void look()
    {
        const Frame before = out.picture;
        out = cat.advance(now);
        ++calls;
        turns += out.picture.facing != before.facing;
        restarts += out.picture.pose == before.pose && out.picture.frame == 0 && before.frame > 0 && before.frame < frameCount(before.pose) - 1;
        if (poses.isEmpty() || poses.last() != out.picture.pose)
            poses << out.picture.pose;
        due = fixedTick ? now + fixedTick : out.nextTickMs < 0 ? std::numeric_limits<qint64>::max() : now + out.nextTickMs;
    }
    void input() { if (!fixedTick) look(); }
    void run(qint64 ms)
    {
        const qint64 end = now + ms;
        while (due <= end) {
            now = due;
            look();
        }
        now = end;
    }
    void move(QPointF to, bool warp = false)
    {
        pointer = to;
        cat.pointerMoved(to, warp, now);
        input();
    }
    void press(Qt::MouseButton button = Qt::LeftButton) { cat.buttonPressed(button, now); input(); }
    void release(Qt::MouseButton button = Qt::LeftButton) { cat.buttonReleased(button, now); input(); }
    void scroll(qreal delta, Qt::Orientation axis = Qt::Vertical) { cat.scrolled(axis, delta, now); input(); }
    void volume(qreal fraction) { cat.volumeChanged(fraction, now); input(); }
    void busy(bool on) { cat.setBusy(on, now); input(); }
    // Follows a path given relative to the current position. Whole pixels, as most mice report them.
    void trace(qint64 ms, int everyMs, const std::function<QPointF(qreal seconds)> &path)
    {
        const QPointF origin = pointer - path(0);
        for (qint64 t = everyMs; t <= ms; t += everyMs) {
            run(everyMs);
            const QPointF p = origin + path(t / 1000.0);
            const QPointF snapped(std::round(p.x()), std::round(p.y()));
            if (snapped != pointer)
                move(snapped);
        }
    }
    bool saw(Pose pose) const { return poses.contains(pose); }
    QPointF body(int size = 72) const { return out.position() - out.anchor() * size / Canvas; }   // top left corner of the picture
    void forget() { poses = {out.picture.pose}; calls = restarts = 0; }
};

// Smooth reach from 0 to 1 with the bell-shaped speed of a hand movement.
qreal reach(qreal t) { t = qBound(0.0, t, 1.0); return t * t * t * (10 - 15 * t + 6 * t * t); }

struct Hand {
    Sim &sim;
    QRandomGenerator random;
    int everyMs = 4;
    qreal uniform(qreal low, qreal high) { return low + (high - low) * random.generateDouble(); }
    void reachBy(QPointF by, int ms) { sim.trace(ms, everyMs, [&](qreal s) { return by * reach(s * 1000 / ms) + polar(uniform(0, 0.7), uniform(0, 360)); }); }
};
}

class BehaviorTest : public QObject
{
    Q_OBJECT
private Q_SLOTS:
    void trailsAndArrivesExactly();
    void gaitFollowsSpeedWithoutFlicker();
    void frameRateDoesNotMatter();
    void jumpsAreCaughtUpQuickly();
    void trembling();
    void facesWhereItGoes();
    void turningDoesNotMakeTheBodyJump();
    void leavingAfterAClickDoesNotEither();
    void pawsKeepUpWithTheGround();
    void tail();
    void busyOnTheWay();
    void clicks();
    void drag();
    void scroll();
    void rollFollowsTheMainDirection();
    void shake_data();
    void shake();
    void purr_data();
    void purr();
    void pettingALargeCat();
    void ordinaryUseIsNotAGesture_data();
    void ordinaryUseIsNotAGesture();
    void noGestureWhileButtonIsHeld();
    void volume();
    void busy();
    void fallsAsleep();
    void wakesUp();
    void blinksAndStretches();
    void priorities();
    void disabledReactionsHaveNoEffect_data();
    void disabledReactionsHaveNoEffect();
    void buttonsAreReleasedEvenIfClicksAreOff();
    void disablingStopsARunningReaction();
    void resetForgetsEverything();
    void sleepsWhenNothingHappens();
    void survivesRandomInput();
    void failureIsPermanentAndHarmless();
};

void BehaviorTest::trailsAndArrivesExactly()
{
    Sim sim;
    QCOMPARE(sim.out.position(), sim.pointer);
    sim.move({1400, 1300});
    qreal before = dist(sim.out.position(), sim.pointer);
    QCOMPARE(before, 500.0);
    int ms = 0;
    for (; sim.out.position() != sim.pointer; ms += 16) {
        QVERIFY(ms < 400);
        QVERIFY(sim.out.nextTickMs <= 16);
        sim.run(16);
        const qreal behind = dist(sim.out.position(), sim.pointer);
        QVERIFY(behind < before);
        before = behind;
    }
    QVERIFY(ms > 100);
    QCOMPARE(sim.out.position().x(), 1400.0);
    QCOMPARE(sim.out.position().y(), 1300.0);
}

void BehaviorTest::gaitFollowsSpeedWithoutFlicker()
{
    // Constant speeds with 15% wobble, at the event rates of touchpads, office mice and gaming mice.
    for (int everyMs : {16, 8, 1}) {
        for (qreal speed : {4., 8., 15., 40., 150., 400., 700., 1000., 1300., 2000., 4000.}) {
            Sim sim({.sleepAfterMs = 0});
            QRandomGenerator random(7);
            qreal x = sim.pointer.x();
            for (int t = 0; t < 3000; t += everyMs) {
                sim.run(everyMs);
                x += speed * everyMs / 1000 * (0.85 + 0.3 * random.generateDouble());
                if (std::floor(x) != sim.pointer.x())
                    sim.move({std::floor(x), 1000});
            }
            const QString context = QStringLiteral("%1 px/s every %2 ms: %3 poses").arg(speed).arg(everyMs).arg(sim.poses.size());
            QList<Pose> expected{Pose::Idle};
            if (speed >= 1000)
                expected << Pose::Run;
            else if (speed >= 15)
                expected << Pose::Walk;
            if (sim.saw(Pose::Run))
                sim.poses.removeOne(Pose::Walk);   // on the way there, unless the first step is a large one
            if (speed <= 8 || speed == 700)   // near a threshold either is fine, flickering is not
                QVERIFY2(sim.poses.size() <= 3, qPrintable(context));
            else
                QVERIFY2(sim.poses == expected, qPrintable(context));
            sim.forget();
            sim.run(900);   // after more it would sit
            QCOMPARE(sim.out.picture.pose, Pose::Idle);
            QVERIFY(sim.poses.size() <= 3);
        }
    }
}

void BehaviorTest::frameRateDoesNotMatter()
{
    Sim fast, slow;
    fast.fixedTick = 8;
    slow.fixedTick = 33;
    qreal largest = 0;
    for (int t = 0; t < 8 * 33 * 40; ++t) {
        for (Sim *sim : {&fast, &slow}) {
            sim->run(1);
            if (t % 5 == 0 && t < 10000)
                sim->move(QPointF(1000, 1000) + polar(600 * std::sin(t / 700.0), t / 11.0));
        }
        if ((t + 1) % (8 * 33) == 0) {   // both have just advanced
            fast.look();
            slow.look();
            largest = qMax(largest, dist(fast.body(), slow.body()));
            if (t < 9000)
                QVERIFY(fast.out.position() != fast.pointer);
        }
    }
    QVERIFY2(largest < 0.01, qPrintable(QString::number(largest)));
}

void BehaviorTest::jumpsAreCaughtUpQuickly()
{
    const auto arrivesWithin = [](Sim &sim, int limit) {
        const qint64 begin = sim.now;
        while (sim.out.position() != sim.pointer && sim.now - begin < 5000)
            sim.run(1);
        return sim.now - begin <= limit;
    };
    {
        Sim sim;   // warp across several monitors: the cat never crosses them
        sim.move({9000, 1500}, true);
        QVERIFY(dist(sim.out.position(), sim.pointer) <= 301);
        QVERIFY(arrivesWithin(sim, 300));
    }
    {
        Sim sim;   // the same without being told that it is a warp
        sim.move({9000, 1500});
        QVERIFY(arrivesWithin(sim, 300));
    }
    {
        Sim sim;   // the farthest distance that is not a jump
        sim.move({2499, 1000});
        QVERIFY(arrivesWithin(sim, 400));
    }
    {
        Sim sim;   // the pointer went elsewhere while no events came in
        sim.run(2000);
        sim.move({2200, 1000});
        QVERIFY(dist(sim.out.position(), sim.pointer) <= 301);
        QVERIFY(arrivesWithin(sim, 300));
    }
    {
        Sim sim;   // short stall of the compositor: no teleport
        sim.move({1500, 1000});
        sim.now += 450;
        sim.look();
        QVERIFY(dist(sim.out.position(), sim.pointer) > 50);
        QVERIFY(arrivesWithin(sim, 300));
        sim.move({1000, 1000});
        sim.now += 3000;   // long stall: just be there
        sim.look();
        QCOMPARE(sim.out.position(), sim.pointer);
    }
}

// A hand that rests on the mouse, or a desk that shakes, must not keep the cat walking on the spot for ever.
void BehaviorTest::trembling()
{
    for (qreal width : {0.3, 1.0, 2.0}) {
        Sim sim;
        QRandomGenerator random(5);
        sim.trace(500, 8, [](qreal s) { return QPointF(800 * s, 0); });
        const QPointF centre = sim.pointer;
        const auto tremble = [&](qint64 ms) {
            for (const qint64 end = sim.now + ms; sim.now < end; sim.run(random.bounded(8, 120)))
                sim.move(centre + QPointF(random.generateDouble() - 0.5, random.generateDouble() - 0.5) * width);
        };
        tremble(3000);
        QCOMPARE(sim.out.picture.pose, Pose::Idle);
        sim.forget();
        tremble(30000);
        QCOMPARE(sim.out.picture.pose, Pose::Sleep);
        QVERIFY(!sim.saw(Pose::Walk));
        QVERIFY(dist(sim.out.position(), sim.pointer) < 3);
    }
    // A slow drift is one walk, not many.
    for (qreal speed : {4., 5., 6., 8., 12.}) {
        Sim sim;
        sim.trace(30000, 8, [=](qreal s) { return QPointF(speed * s, 0); });
        QVERIFY2(sim.poses.count(Pose::Walk) <= 1, qPrintable(QString::number(speed)));
    }
}

void BehaviorTest::facesWhereItGoes()
{
    const Facing clockwise[] = {Facing::Right, Facing::DownRight, Facing::Down, Facing::DownLeft, Facing::Left, Facing::UpLeft, Facing::Up, Facing::UpRight};
    Sim sim;
    for (int turn : {0, 1, 2, 3, 4, 5, 6, 7, 0, 3, 6, 1, 4, 7, 2, 5}) {
        for (qreal off : {-12., 0., 12.}) {
            sim.trace(200, 8, [&](qreal s) { return polar(400 * s, 45 * turn + off); });
            QCOMPARE(sim.out.picture.facing, clockwise[turn]);
        }
    }
    // Exactly between two sectors, with a trembling hand: one decision, then stay with it.
    QRandomGenerator random(3);
    sim.trace(4000, 8, [&](qreal s) { return polar(300 * s, 22.5) + polar(1.5 * random.generateDouble(), 360 * random.generateDouble()); });
    const int turns = sim.turns;
    for (int i = 0; i < 400; ++i) {
        sim.run(8);
        sim.move(sim.pointer + polar(3, 22.5 + (i % 40 < 20 ? 6 : -6)));
    }
    QVERIFY2(sim.turns - turns <= 1, qPrintable(QString::number(sim.turns - turns)));
}

// Left and right are on opposite sides of the pointer. The cat has to go there, except when its paw is needed at once.
void BehaviorTest::turningDoesNotMakeTheBodyJump()
{
    for (int size : {72, 160}) {
        Sim sim({.size = size});
        for (int way : {1, -1, 1}) {
            QPointF before = sim.body(size);
            qreal largest = 0;
            const auto watch = [&] {
                largest = qMax(largest, dist(sim.body(size), before));
                before = sim.body(size);
            };
            for (int i = 0; i < 17; ++i) {
                sim.run(8);
                sim.move(sim.pointer + QPointF(way, 0));
                watch();
            }
            QCOMPARE(sim.out.picture.facing, way > 0 ? Facing::Right : Facing::Left);
            for (int i = 0; i < 400; ++i) {
                sim.run(1);
                watch();
            }
            const QString context = QStringLiteral("size %1: %2 px at once").arg(size).arg(largest);
            QVERIFY2(largest < size * 0.2, qPrintable(context));   // changing sides is 0.7 sizes
            QCOMPARE(sim.out.anchor(), anchor(sim.out.picture.facing));
            QCOMPARE(sim.out.picture.pose, Pose::Idle);
        }
    }
    Sim sim;
    sim.trace(100, 8, [](qreal s) { return QPointF(300 * s, 0); });
    QVERIFY(sim.out.anchor() != anchor(sim.out.picture.facing));
    sim.press();
    QCOMPARE(sim.out.anchor(), anchor(sim.out.picture.facing));
    for (int i = 0; i < 100; ++i) {
        sim.run(8);
        sim.move(sim.pointer + polar(4, i * 7));
        QCOMPARE(sim.out.anchor(), anchor(sim.out.picture.facing));
    }
    QCOMPARE(sim.out.picture.pose, Pose::Drag);
}

void BehaviorTest::leavingAfterAClickDoesNotEither()
{
    for (int pause : {0, 40, 120}) {
        Sim sim;
        sim.trace(400, 8, [](qreal s) { return QPointF(1000 * s, 0); });
        sim.run(300);
        QCOMPARE(sim.out.picture.facing, Facing::Right);
        sim.press();
        sim.run(80);
        sim.release();
        sim.run(pause);
        QPointF before = sim.body();
        for (int i = 0; i < 80; ++i) {
            if (i < 50)
                sim.move(sim.pointer - QPointF(4, 0));
            sim.run(8);
            QVERIFY2(dist(sim.body(), before) < 0.25 * 72, qPrintable(QString::number(dist(sim.body(), before))));
            before = sim.body();
        }
        QCOMPARE(sim.out.picture.facing, Facing::Left);
    }
}

void BehaviorTest::pawsKeepUpWithTheGround()
{
    const auto framesPerSecond = [](int size, qreal speed) {
        Sim sim({.size = size});
        sim.trace(1000, 8, [=](qreal s) { return QPointF(speed * s, 0); });
        int frames = 0;
        for (int i = 0; i < 2000; ++i) {
            const int before = sim.out.picture.frame;
            sim.run(1);
            if (i % 8 == 0)
                sim.move({std::round(1000 + speed * (1000 + i) / 1000), 1000});
            frames += (sim.out.picture.frame - before + frameCount(sim.out.picture.pose)) % frameCount(sim.out.picture.pose);
        }
        return frames / 2.0;
    };
    // A paw goes 16 canvas units backwards during half a cycle. One that slid would cover less ground than the cat.
    const auto matching = [](int size, qreal speed) { return speed / (32.0 * size / Canvas) * frameCount(Pose::Walk); };
    for (qreal speed : {40., 80.})
        QVERIFY2(std::abs(framesPerSecond(72, speed) - matching(72, speed)) < 2, qPrintable(QString::number(framesPerSecond(72, speed))));
    QVERIFY(std::abs(framesPerSecond(160, 150) - matching(160, 150)) < 2);
    for (qreal speed : {400., 3000.}) {   // as fast as looks right
        const qreal frames = framesPerSecond(72, speed);
        QVERIFY2(frames > 28 && frames < 35, qPrintable(QString::number(frames)));
    }
}

void BehaviorTest::tail()
{
    const auto run = [](int everyMs) {
        Sim sim;
        QList<qreal> tails;
        for (int i = 0; i < 800; i += everyMs) {
            sim.move(sim.pointer + QPointF(1.6 * everyMs, 0));
            sim.run(everyMs);
        }
        tails << sim.out.picture.tail;
        qreal low = 0, high = 0;
        for (int i = 0; i < 1500; i += 4) {   // stopped short: over the back, and back again
            sim.run(4);
            low = qMin(low, sim.out.picture.tail);
            if (low < -0.1)
                high = qMax(high, sim.out.picture.tail);
        }
        return tails << low << high << sim.out.picture.tail;
    };
    const QList<qreal> smooth = run(4), rough = run(16);
    QVERIFY(smooth[0] > 0.8);
    QVERIFY(smooth[1] < -0.2 && smooth[1] > -0.8);
    QVERIFY(smooth[2] > 0.03 && smooth[2] < -smooth[1]);
    QCOMPARE(smooth[3], 0.0);
    for (int i = 0; i < 3; ++i)
        QVERIFY2(std::abs(smooth[i] - rough[i]) < 0.12, qPrintable(QString::number(rough[i])));

    Sim slow;
    slow.trace(2000, 8, [](qreal s) { return QPointF(100 * s, 0); });
    QVERIFY(std::abs(slow.out.picture.tail) < 0.25);
    slow.run(2000);
    QCOMPARE(slow.out.picture.tail, 0.0);
    QVERIFY(slow.out.nextTickMs > 16);   // a tail that hangs still costs nothing
}

// A busy program shows while the cat walks too, not only once it sits and waits.
void BehaviorTest::busyOnTheWay()
{
    Sim sim;
    sim.trace(300, 8, [](qreal s) { return QPointF(300 * s, 0); });
    QCOMPARE(sim.out.picture.spinner, -1);
    sim.busy(true);
    QSet<int> steps;
    for (int i = 0; i < 100; ++i) {
        sim.move(sim.pointer + QPointF(3, 0));
        sim.run(10);
        QVERIFY(sim.out.picture.pose == Pose::Walk || sim.out.picture.pose == Pose::Run);
        QVERIFY(sim.out.picture.spinner >= 0 && sim.out.picture.spinner < 8);
        steps << sim.out.picture.spinner;
    }
    QCOMPARE(steps.size(), 8);
    sim.run(1000);
    QCOMPARE(sim.out.picture.pose, Pose::Load);
    QCOMPARE(sim.out.picture.spinner, -1);       // the pose has its own
}

void BehaviorTest::clicks()
{
    const std::pair<Qt::MouseButton, Pose> expected[] = {
        {Qt::LeftButton, Pose::SwatLeft}, {Qt::RightButton, Pose::SwatRight}, {Qt::MiddleButton, Pose::BothPaws}};
    for (const auto &[button, pose] : expected) {
        Sim sim;
        sim.move({1300, 900});
        QVERIFY(sim.out.position() != sim.pointer);
        sim.press(button);
        QCOMPARE(sim.out.picture.pose, pose);
        QCOMPARE(sim.out.picture.frame, 0);
        QCOMPARE(sim.out.position(), sim.pointer);
        sim.run(40);
        sim.release(button);
        sim.run(cycleMs(pose) - 41);
        QCOMPARE(sim.out.picture.pose, pose);
        QCOMPARE(sim.out.picture.frame, frameCount(pose) - 1);
        sim.run(400);
        QCOMPARE(sim.out.picture.pose, Pose::Idle);

        // Quick repeated clicks: every press starts over.
        sim.forget();
        for (int i = 0; i < 5; ++i) {
            sim.press(button);
            QCOMPARE(sim.out.picture.frame, 0);
            sim.run(30);
            sim.release(button);
            sim.run(cycleMs(pose) - 50);
            QVERIFY(sim.out.picture.frame > 0);
        }
        QCOMPARE(sim.poses, (QList<Pose>{Pose::Idle, pose}));
    }
    Sim sim;   // back and forward buttons are not clicks on anything
    sim.press(Qt::BackButton);
    sim.move({1020, 1000});
    QCOMPARE(sim.out.picture.pose, Pose::Walk);
}

void BehaviorTest::drag()
{
    Sim sim;
    sim.press();
    sim.move({1003, 1000});
    QCOMPARE(sim.out.picture.pose, Pose::SwatLeft);   // hands are never quite still during a click
    sim.move({1006, 1000});
    QCOMPARE(sim.out.picture.pose, Pose::Drag);
    sim.trace(1000, 8, [](qreal s) { return QPointF(500 * s, 200 * s); });
    QCOMPARE(sim.out.picture.pose, Pose::Drag);
    QCOMPARE(sim.out.position(), sim.pointer);   // the paw holds on
    sim.run(20000);
    QCOMPARE(sim.out.picture.pose, Pose::Drag);        // until release, even without motion
    sim.press(Qt::RightButton);
    sim.release(Qt::RightButton);
    QCOMPARE(sim.out.picture.pose, Pose::Drag);
    sim.release();
    sim.run(500);
    QCOMPARE(sim.out.picture.pose, Pose::Idle);
    QCOMPARE(sim.poses, (QList<Pose>{Pose::Idle, Pose::SwatLeft, Pose::Drag, Pose::SwatRight, Pose::Idle}));
}

void BehaviorTest::scroll()
{
    for (int direction : {1, -1}) {
        Sim sim;
        const int frames = frameCount(Pose::Roll);
        int steps = 0, last = -1;
        for (int i = 0; i < 300; ++i) {   // 3 s of touchpad scrolling
            sim.scroll(0.4 * direction);
            QCOMPARE(sim.out.picture.pose, Pose::Roll);
            if (last >= 0 && sim.out.picture.frame != last) {
                QCOMPARE(sim.out.picture.frame, (last + direction + frames) % frames);
                ++steps;
            }
            last = sim.out.picture.frame;
            sim.run(10);
            last = sim.out.picture.frame == last ? last : (++steps, sim.out.picture.frame);
        }
        QVERIFY(std::abs(steps - 3000 / frameDurationMs(Pose::Roll)) <= 1);
        const int frame = sim.out.picture.frame;
        sim.scroll(-direction);           // turning round continues from the same frame
        QCOMPARE(sim.out.picture.frame, frame);
        sim.run(250);
        QCOMPARE(sim.out.picture.pose, Pose::Roll);
        sim.run(100 + cycleMs(Pose::Roll));
        QCOMPARE(sim.out.picture.pose, Pose::Idle);
        sim.scroll(0);                    // touchpads end a scroll with an empty event
        QCOMPARE(sim.out.picture.pose, Pose::Idle);
    }

    // However the wheel is turned, the roll ends where it began: with the cat upright.
    for (const QList<int> &pauses : {QList<int>{}, {120, 120}, {200}, {30, 30, 30}, {300, 300}, {500}}) {
        for (int last : {1, -1}) {
            Sim sim;
            sim.scroll(15);
            for (int pause : pauses) {
                sim.run(pause);
                sim.scroll(15 * last);
            }
            const bool forwards = pauses.isEmpty() || last > 0;
            int frame = -1;
            for (int ms = 0; sim.out.picture.pose == Pose::Roll; ++ms) {
                QVERIFY(ms < 350 + cycleMs(Pose::Roll));
                frame = sim.out.picture.frame;
                sim.run(1);
            }
            QCOMPARE(frame, forwards ? frameCount(Pose::Roll) - 1 : 0);
            QCOMPARE(sim.out.picture.pose, Pose::Idle);
        }
    }
}

// Two fingers hardly ever move exactly up or down.
void BehaviorTest::rollFollowsTheMainDirection()
{
    const int frames = frameCount(Pose::Roll);
    const auto rollsForwards = [=](qreal vertical, qreal horizontal, bool horizontalFirst) {
        Sim sim;
        int forwards = 0, backwards = 0, last = -1;
        for (int i = 0; i < 100; ++i) {
            for (bool sideways : {horizontalFirst, !horizontalFirst})
                sim.scroll(sideways ? horizontal : vertical, sideways ? Qt::Horizontal : Qt::Vertical);
            if (last >= 0) {
                forwards += sim.out.picture.frame == (last + 1) % frames;
                backwards += sim.out.picture.frame == (last + frames - 1) % frames;
            }
            last = sim.out.picture.frame;
            sim.run(12);
        }
        return forwards > 15 && backwards == 0 ? 1 : backwards > 15 && forwards == 0 ? -1 : 0;
    };
    for (bool horizontalFirst : {false, true}) {
        for (qreal other : {0.6, -0.6, 3., -3.}) {
            QCOMPARE(rollsForwards(6, other, horizontalFirst), 1);
            QCOMPARE(rollsForwards(-6, other, horizontalFirst), -1);
            QCOMPARE(rollsForwards(other, 6, horizontalFirst), 1);
            QCOMPARE(rollsForwards(other, -6, horizontalFirst), -1);
        }
        QVERIFY(rollsForwards(6, -6, horizontalFirst) != 0);   // exactly diagonal: either way, but no trembling
    }
}

void BehaviorTest::shake_data()
{
    QTest::addColumn<qreal>("width");
    QTest::addColumn<qreal>("angle");
    QTest::addColumn<qreal>("hertz");
    QTest::addColumn<int>("everyMs");
    for (qreal angle : {0., 35., 90., 200.}) {
        QTest::addRow("hard %g", angle) << 400. << angle << 4. << 8;
        QTest::addRow("small and fast %g", angle) << 130. << angle << 6. << 1;
        QTest::addRow("wide %g", angle) << 900. << angle << 2.5 << 4;
        QTest::addRow("touchpad %g", angle) << 250. << angle << 3. << 16;
    }
}

void BehaviorTest::shake()
{
    QFETCH(qreal, width);
    QFETCH(qreal, angle);
    QFETCH(qreal, hertz);
    QFETCH(int, everyMs);
    Sim sim;
    Hand hand{sim, QRandomGenerator(11)};
    // Hands do not move along a line: a flat ellipse, a wandering centre and some noise.
    sim.trace(1500, everyMs, [&](qreal s) {
        const qreal phase = 2 * M_PI * hertz * s;
        return polar(width / 2 * std::sin(phase), angle) + polar(width / 7 * std::cos(phase), angle + 90) + QPointF(40 * s, 25 * s)
            + polar(hand.uniform(0, 1.5), hand.uniform(0, 360));
    });
    QVERIFY(sim.saw(Pose::SpinFall));
    sim.run(3000);
    QVERIFY(!sim.saw(Pose::Purr));
    QCOMPARE(sim.out.picture.pose, Pose::Idle);
}

void BehaviorTest::purr_data()
{
    QTest::addColumn<qreal>("width");
    QTest::addColumn<qreal>("angle");
    QTest::addColumn<qreal>("hertz");
    QTest::addColumn<int>("everyMs");
    for (qreal angle : {0., 45., 80.}) {
        QTest::addRow("gentle %g", angle) << 40. << angle << 2. << 8;
        QTest::addRow("slow %g", angle) << 50. << angle << 1. << 8;
        QTest::addRow("tiny %g", angle) << 16. << angle << 3. << 2;
        QTest::addRow("touchpad %g", angle) << 30. << angle << 2.5 << 16;
    }
}

void BehaviorTest::purr()
{
    QFETCH(qreal, width);
    QFETCH(qreal, angle);
    QFETCH(qreal, hertz);
    QFETCH(int, everyMs);
    Sim sim;
    Hand hand{sim, QRandomGenerator(12)};
    const auto wiggle = [&](qreal s) {
        const qreal phase = 2 * M_PI * hertz * s;
        return polar(width / 2 * std::sin(phase), angle) + polar(width / 8 * std::cos(phase), angle + 90) + polar(hand.uniform(0, 0.4), hand.uniform(0, 360));
    };
    sim.trace(8000, everyMs, wiggle);
    QCOMPARE(sim.out.picture.pose, Pose::Purr);
    const int turns = sim.turns;
    sim.trace(2000, everyMs, wiggle);
    QCOMPARE(sim.turns, turns);           // enjoys it instead of looking left and right all the time
    QCOMPARE(sim.out.picture.pose, Pose::Purr);
    QVERIFY(sim.poses.count(Pose::Purr) == 1 && sim.restarts == 0);   // one long purr, not one per stroke
    QVERIFY(!sim.saw(Pose::SpinFall));
    sim.forget();
    sim.run(1800 + cycleMs(Pose::Purr) + 200);   // it finishes its turn
    QCOMPARE(sim.poses, (QList<Pose>{Pose::Purr, Pose::Idle}));
}

// Strokes across the whole cat, each a little different from the last.
void BehaviorTest::pettingALargeCat()
{
    const auto strokes = [](int size, qreal length, int ms) {
        int purrs = 0;
        for (quint32 seed = 0; seed < 20; ++seed) {
            Sim sim({.size = size});
            Hand hand{sim, QRandomGenerator(seed), 8};
            for (int i = 0; i < 12; ++i) {
                hand.reachBy({(i % 2 ? -length : length) * hand.uniform(0.85, 1.15), hand.uniform(-5, 5)}, ms * hand.uniform(0.9, 1.1));
                sim.run(ms > 500 ? 80 : 0);   // a slow hand rests at the turning points
            }
            purrs += sim.saw(Pose::Purr);
            if (sim.saw(Pose::SpinFall))
                return -1;
        }
        return purrs;
    };
    QCOMPARE(strokes(72, 40, 330), 20);
    QCOMPARE(strokes(72, 72, 1000), 20);  // as slowly as the README suggests
    QCOMPARE(strokes(72, 90, 330), 20);
    QCOMPARE(strokes(160, 110, 400), 20);
    QCOMPARE(strokes(160, 150, 400), 20);
    QCOMPARE(strokes(72, 200, 400), 0);   // far beyond the cat
}

void BehaviorTest::ordinaryUseIsNotAGesture_data()
{
    using Use = std::function<void(Hand &)>;
    QTest::addColumn<Use>("use");
    QTest::newRow("reading along the lines") << Use([](Hand &hand) {
        for (int line = 0; line < 25; ++line) {
            hand.reachBy({hand.uniform(300, 700), hand.uniform(-4, 4)}, hand.uniform(1200, 2500));
            hand.reachBy({-hand.uniform(300, 700), 20}, hand.uniform(180, 400));
        }
    });
    QTest::newRow("skimming short lines") << Use([](Hand &hand) {
        for (int line = 0; line < 60; ++line) {
            hand.reachBy({hand.uniform(60, 200), hand.uniform(-3, 3)}, hand.uniform(400, 900));
            hand.reachBy({-hand.uniform(60, 200), 16}, hand.uniform(120, 250));
        }
    });
    for (bool flat : {false, true}) {
        QTest::newRow(flat ? "drawing ellipses" : "drawing circles") << Use([flat](Hand &hand) {
            for (qreal radius : {4., 7., 12., 20., 30., 50., 90.}) {
                for (qreal hertz : {0.5, 1., 2., 3.}) {
                    for (int way : {1, -1}) {
                        const qreal tilt = hand.uniform(0, 180);
                        hand.sim.trace(5000, hand.everyMs, [&](qreal s) {
                            const qreal phase = 360 * hertz * s * way;
                            const QPointF p = polar(radius, phase);
                            const QPointF q(p.x(), flat ? p.y() * 0.6 : p.y());
                            return polar(q.x(), tilt) + polar(q.y(), tilt + 90) + QPointF(8 * s, 0) + polar(hand.uniform(0, 0.7), hand.uniform(0, 360));
                        });
                    }
                }
            }
        });
    }
    QTest::newRow("drawing triangles") << Use([](Hand &hand) {
        for (int i = 0; i < 90; ++i) {
            const qreal side = i < 45 ? hand.uniform(15, 55) : hand.uniform(100, 400);
            for (int corner = 0; corner < 3; ++corner)
                hand.reachBy(polar(side, 120 * corner + hand.uniform(-8, 8)), hand.uniform(120, 250));
        }
    });
    QTest::newRow("aiming with corrections") << Use([](Hand &hand) {
        for (int target = 0; target < 300; ++target) {
            const qreal angle = hand.uniform(0, 360), far = hand.uniform(80, 1400);
            hand.reachBy(polar(far, angle), 200 + far * hand.uniform(0.2, 0.5));
            qreal error = far * hand.uniform(0.03, 0.12);   // overshoot, back, a little forward again
            for (int i = hand.random.bounded(5), way = 1; i > 0; --i, way = -way, error *= hand.uniform(0.3, 0.7))
                hand.reachBy(polar(error, angle + 90 + way * hand.uniform(60, 120)), hand.uniform(90, 200));
            hand.sim.run(hand.random.bounded(50, 700));
        }
    });
    QTest::newRow("trembling while aiming slowly") << Use([](Hand &hand) {
        for (qreal tremor : {1., 2., 3., 4.})
            hand.sim.trace(20000, hand.everyMs, [&](qreal s) { return QPointF(15 * s + tremor * std::sin(2 * M_PI * 9 * s), 5 * s + tremor * std::sin(2 * M_PI * 7.3 * s)); });
    });
    QTest::newRow("comparing two windows") << Use([](Hand &hand) {
        for (int i = 0; i < 60; ++i) {
            hand.reachBy({i % 2 ? -900. : 900., hand.uniform(-60, 60)}, hand.uniform(350, 600));
            hand.sim.run(hand.random.bounded(0, 400));
        }
    });
    QTest::newRow("browsing a menu") << Use([](Hand &hand) {
        for (int i = 0; i < 200; ++i) {
            hand.reachBy({hand.uniform(-15, 15), hand.uniform(-120, 120)}, hand.uniform(150, 400));
            hand.sim.run(hand.random.bounded(50, 600));
        }
    });
    QTest::newRow("selecting text") << Use([](Hand &hand) {
        for (int i = 0; i < 40; ++i) {
            hand.sim.press();
            for (int j = 0; j < 8; ++j)
                hand.reachBy({j % 2 ? -hand.uniform(20, 300) : hand.uniform(20, 300), hand.uniform(-20, 20)}, hand.uniform(100, 250));
            hand.sim.release();
            hand.reachBy(polar(hand.uniform(20, 300), hand.uniform(0, 360)), 300);
        }
    });
}

void BehaviorTest::ordinaryUseIsNotAGesture()
{
    QFETCH(std::function<void(Hand &)>, use);
    for (int size : {40, 72, 160}) {   // a large cat accepts longer strokes
        for (int everyMs : {1, 8, 16}) {
            for (quint32 seed : {1u, 2u, 3u}) {
                Sim sim({.size = size});
                Hand hand{sim, QRandomGenerator(seed), everyMs};
                use(hand);
                const QString context = QStringLiteral("size %1, every %2 ms, seed %3, after %4 s").arg(size).arg(everyMs).arg(seed).arg((sim.now - Start) / 1000);
                QVERIFY2(!sim.saw(Pose::SpinFall), qPrintable(context));
                QVERIFY2(!sim.saw(Pose::Purr), qPrintable(context));
            }
        }
    }
}

void BehaviorTest::noGestureWhileButtonIsHeld()
{
    for (Qt::MouseButton button : {Qt::LeftButton, Qt::BackButton}) {
        for (qreal width : {40., 400.}) {
            Sim sim;
            const auto wiggle = [&](qreal s) { return QPointF(width / 2 * std::sin(2 * M_PI * 3 * s), 0); };
            sim.trace(2 * 333 / 2, 4, wiggle);   // nearly there when the button goes down
            sim.press(button);
            sim.trace(4000, 4, wiggle);
            sim.release(button);
            sim.run(1000);
            QVERIFY(!sim.saw(Pose::SpinFall));
            QVERIFY(!sim.saw(Pose::Purr));
        }
    }
}

void BehaviorTest::volume()
{
    Sim sim;
    sim.volume(0.3);
    QCOMPARE(sim.out.picture.pose, Pose::Meow);
    QCOMPARE(sim.out.picture.loudness, 0.3);
    for (int i = 0; i < 30; ++i) {   // holding the volume key
        sim.run(100);
        sim.volume(0.3 + i * 0.05);
        QCOMPARE(sim.out.picture.pose, Pose::Meow);
    }
    QCOMPARE(sim.out.picture.loudness, 1.0);
    QVERIFY(sim.poses.count(Pose::Meow) == 1 && sim.restarts == 0);
    sim.run(1500);
    QCOMPARE(sim.out.picture.pose, Pose::Idle);
    sim.volume(0);
    QCOMPARE(sim.out.picture.pose, Pose::Meow);
    QCOMPARE(sim.out.picture.loudness, 0.0);
}

void BehaviorTest::busy()
{
    Sim sim;
    sim.busy(true);
    QCOMPARE(sim.out.picture.pose, Pose::Load);
    sim.trace(500, 8, [](qreal s) { return QPointF(300 * s, 0); });
    QCOMPARE(sim.out.picture.pose, Pose::Walk);
    sim.run(500);
    QCOMPARE(sim.out.picture.pose, Pose::Load);
    sim.run(60000);                      // no nap while working
    QCOMPARE(sim.out.picture.pose, Pose::Load);
    sim.busy(false);
    QCOMPARE(sim.out.picture.pose, Pose::Idle);  // idle time starts now
    // A shake cut short by a click leaves an end time in the future; the loop must cope.
    sim.busy(true);
    sim.trace(1000, 8, [](qreal s) { return QPointF(200 * std::sin(2 * M_PI * 4 * s), 0); });
    sim.press();
    sim.release();
    while (sim.out.picture.pose != Pose::Load)
        sim.run(5);
    QVERIFY(sim.out.picture.frame >= 0);
}

void BehaviorTest::fallsAsleep()
{
    Sim sim;
    sim.run(3990);
    QCOMPARE(sim.out.picture.pose, Pose::Idle);
    sim.run(20);
    QCOMPARE(sim.out.picture.pose, Pose::Sit);
    sim.run(10980);
    QCOMPARE(sim.out.picture.pose, Pose::Sit);
    sim.run(20);
    QCOMPARE(sim.out.picture.pose, Pose::LieDown);
    sim.run(cycleMs(Pose::LieDown));
    QCOMPARE(sim.out.picture.pose, Pose::Sleep);
    sim.run(3600'000);
    QCOMPARE(sim.poses, (QList<Pose>{Pose::Idle, Pose::Sit, Pose::LieDown, Pose::Sleep}));

    Sim awake({.sleepAfterMs = 0});
    awake.run(3600'000);
    QVERIFY(awake.saw(Pose::Sit));
    QVERIFY(!awake.saw(Pose::LieDown));
    QVERIFY(!awake.saw(Pose::Sleep));

    Sim tired({.sleepAfterMs = 2000});
    tired.run(10000);
    QCOMPARE(tired.poses, (QList<Pose>{Pose::Idle, Pose::LieDown, Pose::Sleep}));
}

void BehaviorTest::wakesUp()
{
    Sim sim;
    sim.run(30000);
    sim.forget();
    for (int i = 0; i < 20; ++i) {   // a truck drives by
        sim.run(50);
        sim.move({1000. + i % 3, 1000});
        QCOMPARE(sim.out.picture.pose, Pose::Sleep);
    }
    sim.run(1000);
    sim.move({1000, 1000});
    sim.run(300);

    // Nudged: it gets up where it is, and then walks over.
    sim.trace(100, 5, [](qreal s) { return QPointF(0, 200 * s); });
    const QPointF bed = sim.body();
    QCOMPARE(sim.out.picture.pose, Pose::WakeUp);
    while (sim.out.picture.pose == Pose::WakeUp) {
        QCOMPARE(sim.body(), bed);
        QCOMPARE(sim.out.picture.facing, Facing::Left);
        sim.run(1);
    }
    QCOMPARE(sim.out.picture.pose, Pose::Walk);
    QCOMPARE(sim.out.picture.facing, Facing::Down);
    sim.run(1000);
    QCOMPARE(sim.poses, (QList<Pose>{Pose::Sleep, Pose::WakeUp, Pose::Walk, Pose::Idle}));
    QCOMPARE(sim.out.position(), sim.pointer);

    // Nudged so that it lies on what the user points at: it makes way at once.
    Sim lying;
    lying.run(30000);
    lying.forget();
    lying.trace(200, 5, [](qreal s) { return QPointF(150 * s, 0); });
    lying.run(300);
    QVERIFY(!QRectF(lying.body() + QPointF(15, 25), QSizeF(42, 39)).contains(lying.pointer));

    // Disturbed when it has only begun to lie down: it does not pretend to have slept.
    for (int late : {20, 100, 300}) {
        Sim tired;
        while (tired.out.picture.pose != Pose::LieDown)
            tired.run(10);
        tired.run(late);
        tired.forget();
        tired.trace(60, 5, [](qreal s) { return QPointF(-200 * s, 0); });
        tired.run(1000);
        QVERIFY(!tired.saw(Pose::WakeUp) && !tired.saw(Pose::Sleep));
    }

    // The pointer leaves: it never glides along lying down, and does not fall behind either.
    sim.run(30000);
    sim.forget();
    const QPointF corner = sim.body();
    sim.trace(400, 8, [&](qreal s) { return QPointF(1100 * s, 0); });
    QCOMPARE(sim.poses, (QList<Pose>{Pose::Sleep, Pose::WakeUp, Pose::Run}));
    QVERIFY(dist(sim.body(), corner) > 300);
    QVERIFY(dist(sim.out.position(), sim.pointer) < 100);
    sim.run(1000);
    QCOMPARE(sim.out.picture.pose, Pose::Idle);

    sim.run(30000);
    sim.press();                 // a click is answered at once
    QCOMPARE(sim.out.picture.pose, Pose::SwatLeft);
    QCOMPARE(sim.out.position(), sim.pointer);
    sim.release();
    sim.run(1000);
    QCOMPARE(sim.out.picture.pose, Pose::Idle);
}

void BehaviorTest::blinksAndStretches()
{
    Sim sim({.sleepAfterMs = 0});
    int blinks = 0, stretches = 0, last = 0;
    qint64 still = 0;
    Pose pose = Pose::Idle;
    const int minutes = 10;
    while (sim.now < Start + minutes * 60000) {
        const qint64 before = sim.now;
        const int frame = sim.out.picture.frame;
        sim.run(sim.out.nextTickMs);
        still += frame == 0 ? sim.now - before : 0;
        blinks += sim.out.picture.pose != Pose::Stretch && last == 0 && sim.out.picture.frame > 0;
        stretches += sim.out.picture.pose == Pose::Stretch && pose != Pose::Stretch;
        last = sim.out.picture.frame;
        pose = sim.out.picture.pose;
    }
    QVERIFY2(blinks >= minutes * 8 && blinks <= minutes * 25, qPrintable(QString::number(blinks)));
    QCOMPARE(stretches, minutes);
    QVERIFY(still > minutes * 60000 / 2);

    // The next one would be due after 55 s. Not when the pointer has just stopped, nor when falling asleep.
    for (int lastMove : {54000, 55100 - 15000 - cycleMs(Pose::WakeUp)}) {
        Sim nearby;
        nearby.run(lastMove);
        nearby.move({1100, 1000});
        nearby.run(20000);
        QVERIFY(!nearby.saw(Pose::Stretch));
    }
}

void BehaviorTest::priorities()
{
    Sim sim;
    sim.busy(true);
    QCOMPARE(sim.out.picture.pose, Pose::Load);
    sim.move({1100, 1000});
    QCOMPARE(sim.out.picture.pose, Pose::Run);
    sim.scroll(15);
    QCOMPARE(sim.out.picture.pose, Pose::Roll);
    sim.volume(0.5);
    QCOMPARE(sim.out.picture.pose, Pose::Meow);
    sim.scroll(15);
    QCOMPARE(sim.out.picture.pose, Pose::Meow);
    sim.press();
    QCOMPARE(sim.out.picture.pose, Pose::SwatLeft);
    sim.volume(0.6);
    QCOMPARE(sim.out.picture.pose, Pose::SwatLeft);
    sim.move({1110, 1000});
    QCOMPARE(sim.out.picture.pose, Pose::Drag);
    sim.volume(0.7);
    sim.scroll(15);
    QCOMPARE(sim.out.picture.pose, Pose::Drag);
    sim.release();
    sim.run(cycleMs(Pose::SwatLeft));
    QCOMPARE(sim.out.picture.pose, Pose::Meow);   // was only covered
    sim.run(1000);
    QCOMPARE(sim.out.picture.pose, Pose::Load);

    // A click ends a roll for good, or it would go on upside down.
    sim.scroll(15);
    sim.run(100);
    sim.press();
    sim.release();
    sim.forget();
    sim.run(2000);
    QVERIFY(!sim.saw(Pose::Roll));

    // A click interrupts a fall for good, and a shake silences purring.
    const auto wiggle = [&sim](qreal width, int ms) { sim.trace(ms, 4, [=](qreal s) { return QPointF(width / 2 * std::sin(2 * M_PI * 5 * s), 0); }); };
    wiggle(40, 2000);
    QCOMPARE(sim.out.picture.pose, Pose::Purr);
    while (sim.out.picture.pose != Pose::SpinFall)
        wiggle(300, 200);
    sim.scroll(15);
    QCOMPARE(sim.out.picture.pose, Pose::SpinFall);
    sim.press();
    sim.release();
    sim.forget();
    sim.run(3000);
    QVERIFY(!sim.saw(Pose::SpinFall));
    QVERIFY(!sim.saw(Pose::Purr));
}

void BehaviorTest::disabledReactionsHaveNoEffect_data()
{
    using Input = std::function<void(Sim &)>;
    QTest::addColumn<Settings>("off");
    QTest::addColumn<Input>("input");
    QTest::newRow("clicks") << Settings{.clicks = false} << Input([](Sim &sim) { sim.press(); sim.run(50); sim.release(); });
    QTest::newRow("scroll") << Settings{.scroll = false} << Input([](Sim &sim) { sim.scroll(15); });
    QTest::newRow("volume") << Settings{.volume = false} << Input([](Sim &sim) { sim.volume(0.5); });
    QTest::newRow("busy") << Settings{.busy = false} << Input([](Sim &sim) { sim.busy(true); });
}

void BehaviorTest::disabledReactionsHaveNoEffect()
{
    QFETCH(Settings, off);
    QFETCH(std::function<void(Sim &)>, input);
    Sim reacting, with(off), without(off);
    input(reacting);
    QVERIFY(reacting.poses.size() > 1);
    // Awake, walking, sitting and asleep.
    for (int wait : {100, 5000, 30000}) {
        for (Sim *sim : {&with, &without})
            sim->trace(100, 8, [](qreal s) { return QPointF(900 * s, 0); });
        with.move(with.pointer + QPointF(60, 0));
        without.move(without.pointer + QPointF(60, 0));
        for (int i = 0; i < 2; ++i) {
            const qint64 before = with.now;
            input(with);
            without.run(with.now - before);
            for (Sim *sim : {&with, &without})
                sim->look();
            QCOMPARE(with.out.position(), without.out.position());
            QCOMPARE(with.out.picture.pose, without.out.picture.pose);
            QCOMPARE(with.out.picture.frame, without.out.picture.frame);
            QCOMPARE(with.out.nextTickMs, without.out.nextTickMs);
            with.run(wait);
            without.run(wait);
        }
    }
    QCOMPARE(with.poses, without.poses);
}

void BehaviorTest::buttonsAreReleasedEvenIfClicksAreOff()
{
    Sim sim({.clicks = false});
    sim.press();
    sim.release();
    sim.trace(6000, 8, [](qreal s) { return QPointF(20 * std::sin(2 * M_PI * 2 * s), 0); });
    QVERIFY(sim.saw(Pose::Purr));   // no gestures while a button is held, but none is
}

void BehaviorTest::disablingStopsARunningReaction()
{
    const auto hard = [](qreal s) { return QPointF(200 * std::sin(2 * M_PI * 4 * s), 0); };
    const auto gentle = [](qreal s) { return QPointF(20 * std::sin(2 * M_PI * 3 * s), 0); };
    Sim noShake({.shake = false}), noPurr({.purr = false});
    for (Sim *sim : {&noShake, &noPurr}) {
        sim->trace(2000, 4, hard);
        sim->run(1000);
        sim->trace(5000, 4, gentle);
        sim->run(3000);
    }
    QVERIFY(!noShake.saw(Pose::SpinFall));
    QVERIFY(noShake.saw(Pose::Purr));
    QVERIFY(noPurr.saw(Pose::SpinFall));
    QVERIFY(!noPurr.saw(Pose::Purr));

    const Settings none{.clicks = false, .scroll = false, .shake = false, .purr = false, .volume = false, .busy = false};
    Sim sim;
    sim.cat.setBusy(true, sim.now);
    sim.cat.scrolled(Qt::Vertical, 15, sim.now);
    sim.cat.volumeChanged(0.5, sim.now);
    sim.cat.buttonPressed(Qt::LeftButton, sim.now);
    sim.cat.pointerMoved({1020, 1000}, false, sim.now);
    sim.cat.setSettings(none);
    sim.forget();
    sim.look();
    sim.run(1000);
    QCOMPARE(sim.out.picture.pose, Pose::Idle);
    QCOMPARE(sim.poses, (QList<Pose>{Pose::Idle, Pose::Walk, Pose::Idle}));
}

void BehaviorTest::resetForgetsEverything()
{
    Sim sim({.sleepAfterMs = 1500});
    sim.press();
    sim.move({1200, 1000});
    sim.cat.volumeChanged(0.5, sim.now);
    sim.cat.setBusy(true, sim.now);
    sim.now += 100000;
    sim.cat.reset({50, 60}, sim.now);
    sim.forget();
    sim.look();
    QCOMPARE(sim.out.picture.pose, Pose::Idle);
    QCOMPARE(sim.out.position(), QPointF(50, 60));
    sim.move({52, 60});
    QCOMPARE(sim.out.picture.pose, Pose::Idle);
    sim.move({70, 60});
    QCOMPARE(sim.out.picture.pose, Pose::Walk);   // the button is not held any more
    sim.run(2000);
    QCOMPARE(sim.out.picture.pose, Pose::LieDown);   // settings are kept
}

void BehaviorTest::sleepsWhenNothingHappens()
{
    Sim sim;
    sim.run(30000);
    QCOMPARE(sim.out.picture.pose, Pose::Sleep);
    QVERIFY(sim.out.nextTickMs > 16);
    sim.forget();
    sim.run(80000);
    QVERIFY(sim.calls <= 80000 / frameDurationMs(Pose::Sleep) + 1);
    QCOMPARE(sim.out.nextTickMs, -1);     // nobody is watching any more
    QCOMPARE(sim.out.picture.frame, 0);
    sim.move({990, 1000});
    QCOMPARE(sim.out.picture.pose, Pose::WakeUp);

    Sim idle({.sleepAfterMs = 0});
    idle.run(1);
    QVERIFY(idle.out.nextTickMs >= 900);  // until the first blink
    idle.run(5000);
    idle.forget();
    idle.run(600'000);
    const int perCycle = frameCount(Pose::Sit) + 1;
    QVERIFY2(idle.calls < 200 * perCycle + 10 * frameCount(Pose::Stretch) + 20, qPrintable(QString::number(idle.calls)));

    Sim loading;
    loading.busy(true);
    loading.forget();
    loading.run(10000);
    QVERIFY(loading.calls <= 10000 / frameDurationMs(Pose::Load) + 1);

    Sim held;   // dragging without motion only animates
    held.press();
    held.move({1010, 1000});
    held.run(1000);
    held.forget();
    held.run(10000);
    QVERIFY(held.calls <= 10000 / frameDurationMs(Pose::Drag) + 1);
}

// Whatever goes wrong in the core, the compositor must get an answer: the effect then brings the pointer back.
void BehaviorTest::failureIsPermanentAndHarmless()
{
    const Palette black = builtinPalette(Coat::Black, Style::Sticker);
    Actor cat;
    cat.reset({}, 0);
    QCOMPARE(cat.render({}, black, 90).size(), QSize(90, 90));
    QVERIFY(cat.renderDot(9, Qt::blue).width() == 9 && !cat.failed());
    QVERIFY(cat.render({.pose = Pose(99)}, black, 90).isNull());
    QVERIFY(cat.failed());
    QVERIFY(cat.advance(10).nextTickMs == -1);
    cat.pointerMoved({qQNaN(), 1e300}, false, 20);
    cat.buttonPressed(Qt::LeftButton, 30);
    QVERIFY(cat.render({}, black, 90).isNull() && cat.renderDot(9, Qt::blue).isNull() && cat.failed());

    Actor odd;   // nonsense that is no failure
    odd.pointerMoved({qQNaN(), qInf()}, false, 5);
    odd.advance(std::numeric_limits<qint64>::max() / 4);
    odd.volumeChanged(qQNaN(), 1);
    odd.advance(-5);
}

void BehaviorTest::survivesRandomInput()
{
    Sim sim;
    QRandomGenerator random(20240607);
    const Qt::MouseButton buttons[] = {Qt::LeftButton, Qt::RightButton, Qt::MiddleButton, Qt::BackButton};
    const auto check = [&] {
        QVERIFY(int(sim.out.picture.pose) >= 0 && int(sim.out.picture.pose) < PoseCount);
        QVERIFY(sim.out.picture.frame >= 0 && sim.out.picture.frame < frameCount(sim.out.picture.pose));
        QVERIFY(int(sim.out.picture.facing) >= 0 && int(sim.out.picture.facing) < FacingCount);
        QVERIFY(std::isfinite(sim.out.position().x()) && std::isfinite(sim.out.position().y()));
        QVERIFY(sim.out.picture.loudness >= 0 && sim.out.picture.loudness <= 1);
        QVERIFY(sim.out.nextTickMs == -1 || sim.out.nextTickMs >= 1);
        QVERIFY(dist(sim.out.position(), sim.pointer) <= 1501);
    };
    for (int i = 0; i < 200000; ++i) {
        const int kind = random.bounded(100);
        const Qt::MouseButton button = buttons[random.bounded(4)];
        if (kind < 70)
            sim.move(sim.pointer + polar(std::pow(random.generateDouble(), 4) * 200, random.bounded(360)));
        else if (kind < 71)
            sim.move(QPointF(random.bounded(8000), random.bounded(3000)), random.bounded(2));
        else if (kind < 76)
            sim.press(button);
        else if (kind < 84)
            sim.release(button);
        else if (kind < 90)
            sim.scroll(random.bounded(31) - 15);
        else if (kind < 93)
            sim.volume(random.generateDouble() * 1.4 - 0.2);
        else if (kind < 95)
            sim.busy(random.bounded(2));
        else if (kind < 96)
            sim.cat.setSettings({random.bounded(40, 161), random.bounded(4) * 5000, random.bounded(4) > 0, random.bounded(4) > 0, random.bounded(4) > 0,
                                 random.bounded(4) > 0, random.bounded(4) > 0, random.bounded(4) > 0});
        else if (kind < 97)
            sim.trace(1200, 8, [&, width = random.bounded(2) ? 30 : 300](qreal s) { return QPointF(width * std::sin(20 * s) / 2, 0); });
        check();
        if (QTest::currentTestFailed())
            QFAIL(qPrintable(QStringLiteral("after %1 events").arg(i)));
        sim.run(random.bounded(1000) == 0 ? random.bounded(40000) : random.bounded(30));
        check();
        if (i % 1000 == 0) {
            sim.run(450);
            QCOMPARE(sim.out.position(), sim.pointer);
        }
    }
    for (int pose = 0; pose < PoseCount; ++pose)
        QVERIFY2(sim.saw(Pose(pose)), qPrintable(QString::number(pose)));
    for (Qt::MouseButton button : buttons)
        sim.release(button);
    sim.busy(false);
    sim.cat.setSettings({});
    sim.run(100000);
    QCOMPARE(sim.out.picture.pose, Pose::Sleep);
    QCOMPARE(sim.out.position(), sim.pointer);
}

QTEST_GUILESS_MAIN(BehaviorTest)
#include "behavior_test.moc"
