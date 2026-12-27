// SPDX-FileCopyrightText: 2026 Cat and Mouse contributors
// SPDX-License-Identifier: GPL-2.0-or-later
#include "stage.h"
#include <KColorUtils>
#include <QBitmap>
#include <QGridLayout>
#include <QKeyEvent>
#include <QPainter>
#include <QPainterPath>
#include <QTimerEvent>
#include <algorithm>
#include <array>
#include <cmath>
#include <numbers>

using namespace Qt::StringLiterals;
using Cat::Pose;

namespace CatAndMouse
{
static constexpr int StageWidth = 400, StageHeight = 520, Padding = 18, ChipsPerRow = 6;
static constexpr QSizeF Table(268, 88);
static constexpr int LargestDot = 96;               // on the turntable
static constexpr int LoopMs = 2600, RestMs = 700;   // how long a pose runs on, and how long the last frame of others stays

struct Act {
    QString name;
    QList<Pose> poses;   // one after the other, again and again
};
static const QList<Act> &acts()
{
    static const QList<Act> list{
        {u"走路"_s, {Pose::Walk}},      {u"跑步"_s, {Pose::Run}},   {u"揮掌"_s, {Pose::SwatLeft, Pose::SwatRight, Pose::BothPaws}},
        {u"拖曳"_s, {Pose::Drag}},      {u"打滾"_s, {Pose::Roll}},  {u"等待"_s, {Pose::Load}},
        {u"伸懶腰"_s, {Pose::Stretch}}, {u"呼嚕"_s, {Pose::Purr}},  {u"頭暈"_s, {Pose::SpinFall}},
        {u"喵"_s, {Pose::Meow}},        {u"坐下"_s, {Pose::Sit}},   {u"睡覺"_s, {Pose::LieDown, Pose::Sleep, Pose::Sleep, Pose::WakeUp}},
    };
    return list;
}
static const QList<Pose> &posesOf(int act)
{
    static const QList<Pose> quiet{Pose::Idle, Pose::Stretch, Pose::Idle, Pose::Walk, Pose::Sit, Pose::Purr};
    return act < 0 ? quiet : acts()[act].poses;
}

static QRect outline(const QImage &image)
{
    return QRegion(QBitmap::fromImage(image.createAlphaMask(Qt::ThresholdDither))).boundingRect();
}

Cat::Actor &artist()
{
    static Cat::Actor artist;
    return artist;
}

QImage portrait(Pose pose, const Cat::Palette &palette, int size, qreal ratio)
{
    const Cat::Frame frame{.pose = pose, .frame = pose == Pose::Roll ? 1 : pose == Pose::SwatLeft ? 2 : pose == Pose::SpinFall ? Cat::timing(pose).frames * 3 / 5 : 3};
    // As large as fits, but a curled up cat must not look larger than a standing one.
    const QSize drawn = outline(artist().render(frame, palette, Cat::Canvas)).size();
    const qreal scale = size * ratio / qMax(74, qMax(drawn.width(), drawn.height()));
    const QImage image = artist().render(frame, palette, qRound(Cat::Canvas * scale));
    return image.copy(outline(image));
}

QImage closeUp(const Cat::Palette &palette, int size, qreal ratio)
{
    const int pixels = qRound(size * ratio);
    const qreal scale = pixels / 40.0;   // the same part of the canvas as in desktop/windows/icon.rs
    return artist().render({.pose = Pose::Sit, .facing = Cat::Facing::Down}, palette, qRound(Cat::Canvas * scale)).copy(qRound(28 * scale), qRound(9.5 * scale), pixels, pixels);
}

// Where the paws stand on the canvas. It depends on the facing, because the cat makes room for the pointer.
static QPointF footing(Cat::Facing facing)
{
    static const auto points = [] {
        std::array<QPointF, Cat::FacingCount> points;
        for (int i = 0; i < Cat::FacingCount; ++i) {
            const QImage cat = artist().render({.facing = Cat::Facing(i)}, Cat::builtinPalette(Cat::Coat::Black, Cat::Style::Sticker), Cat::Canvas);
            const int bottom = outline(cat).bottom();
            points[i] = {outline(cat.copy(0, bottom - 13, Cat::Canvas, 14)).center().x() + 0.5, bottom - 6.0};
        }
        return points;
    }();
    return points[int(facing)];
}

Stage::Stage()
{
    setMinimumSize(StageWidth, StageHeight);
    setSizePolicy(QSizePolicy::Fixed, QSizePolicy::Preferred);
    setFocusPolicy(Qt::TabFocus);
    setCursor(Qt::OpenHandCursor);
    setAccessibleName(u"貓咪預覽"_s);
    setAccessibleDescription(u"用左右鍵讓貓咪轉身"_s);
    m_angle.to(-45, false);

    auto *grid = new QGridLayout(this);
    grid->setContentsMargins(Padding, Padding, Padding, Padding);
    grid->setSpacing(6);
    grid->setRowStretch(0, 1);
    int widest = 0;
    for (int i = 0; i < acts().size(); ++i) {
        auto *chip = new Chip(acts()[i].name);
        chip->setCheckable(true);
        chip->setCursor(Qt::ArrowCursor);
        connect(chip, &QAbstractButton::clicked, this, [this, i](bool on) { perform(on ? i : -1); });
        grid->addWidget(chip, 1 + i / ChipsPerRow, i % ChipsPerRow);
        grid->setColumnStretch(i % ChipsPerRow, 1);
        m_chips.append(chip);
        widest = qMax(widest, chip->sizeHint().width());
    }
    setMinimumWidth(qMax(StageWidth, ChipsPerRow * (widest + grid->spacing()) + 2 * Padding));   // the columns are equal; large fonts need more
}

void Stage::setLook(const Cat::Palette &palette)
{
    m_palette = palette;
    showFrame();
}

void Stage::setSize(int size)
{
    m_size = size;
    showFrame();
}

void Stage::setDot(int diameter, const QColor &color)
{
    m_dot = diameter;
    m_dotColor = color;
    showFrame();
}

void Stage::play(Pose pose)
{
    perform(std::ranges::find_if(acts(), [pose](const Act &act) { return act.poses.contains(pose); }) - acts().begin());
}

void Stage::perform(int act)
{
    m_act = act;
    m_step = m_frame = 0;
    for (int i = 0; i < m_chips.size(); ++i)
        m_chips[i]->setChecked(i == act);
    startTimer();
    showFrame();
}

void Stage::startTimer()
{
    m_timer.start(Cat::timing(posesOf(m_act)[m_step]).ms, this);
}

void Stage::timerEvent(QTimerEvent *event)
{
    if (event->timerId() != m_timer.timerId())
        return QWidget::timerEvent(event);
    const QList<Pose> &poses = posesOf(m_act);
    const Pose pose = poses[m_step];
    const auto [frames, ms, loops] = Cat::timing(pose);
    ++m_frame;
    if (m_frame * ms >= (loops ? LoopMs : frames * ms + RestMs)) {
        m_step = (m_step + 1) % poses.size();
        // The same pose once more goes on where it is, or it would stumble.
        m_frame = loops && poses[m_step] == pose ? m_frame % frames : 0;
        startTimer();
    } else if (!loops && m_frame >= frames) {
        return;   // holds its last frame
    }
    showFrame();
}

void Stage::showFrame()
{
    update(0, 0, width(), m_chips.first()->y());
}

Cat::Facing Stage::facing() const
{
    const int eighth = qRound(m_angle.now() / 45) % Cat::FacingCount;
    return Cat::Facing((eighth + Cat::FacingCount) % Cat::FacingCount);
}

void Stage::turn(qreal degrees, bool settle)
{
    m_angle.to(settle ? qRound(degrees / 45) * 45 : degrees, settle);
}

void Stage::mousePressEvent(QMouseEvent *event)
{
    if (event->button() != Qt::LeftButton)
        return event->ignore();
    m_pressed = event->pos();
    m_dragStart = m_angle.now();
    setCursor(Qt::ClosedHandCursor);
}

void Stage::mouseMoveEvent(QMouseEvent *event)
{
    if (event->buttons() & Qt::LeftButton)
        turn(m_dragStart - (event->pos().x() - m_pressed.x()) * 180 / Table.width(), false);   // the front follows the hand
}

void Stage::mouseReleaseEvent(QMouseEvent *event)
{
    if (event->button() != Qt::LeftButton)
        return event->ignore();
    turn(m_angle.now(), true);
    setCursor(Qt::OpenHandCursor);
}

void Stage::keyPressEvent(QKeyEvent *event)
{
    if (event->key() != Qt::Key_Left && event->key() != Qt::Key_Right)
        return QWidget::keyPressEvent(event);
    turn(m_angle.endValue().toReal() + (event->key() == Qt::Key_Left ? 45 : -45), true);
}

// The cat and the dot next to it, with the same rounding as in the effect.
void Stage::drawCat(QPainter &p, const QPointF &topLeft, qreal size)
{
    const qreal ratio = devicePixelRatioF();
    const int pixels = qMin(qRound(size * ratio), Cat::MaxPixels);
    QImage cat = artist().render({.pose = posesOf(m_act)[m_step], .frame = m_frame, .facing = facing(), .loudness = 0.8}, m_palette, pixels);
    cat.setDevicePixelRatio(ratio);
    drawSharp(p, topLeft, cat);
    if (m_dot == 0)
        return;
    const int diameter = qRound(m_dot * size / m_size * ratio) | 1;
    QImage dot = artist().renderDot(diameter, m_dotColor);
    dot.setDevicePixelRatio(ratio);
    const QPoint anchor = (Cat::anchor(facing()) * pixels / Cat::Canvas).toPoint();
    drawSharp(p, topLeft + QPointF(anchor - QPoint(diameter / 2, diameter / 2)) / ratio, dot);
}

void Stage::paintEvent(QPaintEvent *)
{
    QPainter p(this);
    p.setRenderHint(QPainter::Antialiasing);
    const Tones tones(this);
    QPainterPath card;
    card.addRoundedRect(rect(), 20, 20);
    p.fillPath(card, tones.well);
    p.setClipPath(card);

    const QPointF centre(width() / 2.0, m_chips.first()->y() - 96);
    const QSizeF radius = Table / 2;
    p.setPen(Qt::NoPen);
    p.setBrush(KColorUtils::mix(tones.card, Qt::black, 0.16));
    p.drawEllipse(centre + QPointF(0, 7), radius.width(), radius.height());
    p.drawRect(QRectF(centre.x() - radius.width(), centre.y(), Table.width(), 7));
    p.setBrush(tones.card);
    p.drawEllipse(centre, radius.width(), radius.height());
    p.setBrush(KColorUtils::mix(tones.card, tones.text, 0.16));
    // One mark for each facing. They turn with the table.
    for (int i = 0; i < Cat::FacingCount; ++i) {
        const qreal angle = (180 + m_angle.now() + 45 * i) * std::numbers::pi / 180;
        const QPointF mark = centre + QPointF(std::cos(angle) * radius.width(), std::sin(angle) * radius.height()) * 0.88;
        p.drawEllipse(mark, 4, 1.6);
    }

    // The large cat also grows a little with the size, so that the slider can be seen to work here too.
    const qreal size = qMin(260 + 0.4 * m_size, qreal(LargestDot) * m_size / qMax(1, m_dot));
    drawCat(p, centre - footing(facing()) * size / Cat::Canvas, size);

    p.setPen(tones.muted);
    p.setFont(smallFont(this));
    const int line = p.fontMetrics().height();
    p.drawText(QRect(Padding, Padding - 2, width(), line), Qt::AlignVCenter, u"實際大小"_s);
    p.drawText(QRect(0, Padding - 2, width() - Padding, line), Qt::AlignVCenter | Qt::AlignRight, u"左右拖曳，讓貓咪轉身"_s);
    drawCat(p, QPointF(Padding - m_size * 0.1, Padding + line + 6), m_size);   // most canvases are empty at the left edge

    if (hasFocus()) {
        p.setPen(QPen(palette().color(QPalette::Highlight), 2));
        p.setBrush(Qt::NoBrush);
        p.drawRoundedRect(QRectF(rect()).adjusted(1, 1, -1, -1), 19, 19);
    }
}
}
