// SPDX-FileCopyrightText: 2026 Cat and Mouse contributors
// SPDX-License-Identifier: GPL-2.0-or-later
#include "controls.h"
#include <KColorScheme>
#include <KColorUtils>
#include <QColorDialog>
#include <QFocusFrame>
#include <QHBoxLayout>
#include <QLineEdit>
#include <QMouseEvent>
#include <QPainter>
#include <QStyle>
#include <algorithm>

using namespace Qt::StringLiterals;

namespace CatAndMouse
{
static constexpr int RingRoom = 3;   // left free around a control for drawRing()
static constexpr int SwitchWidth = 40, SwitchHeight = 22, HandleRadius = 8;

Tones::Tones(const QWidget *widget)
{
    const QPalette palette = widget->palette();
    const QColor window = palette.color(QPalette::Window);
    text = palette.color(QPalette::WindowText);
    const bool dark = KColorUtils::luma(window) < KColorUtils::luma(text);
    card = KColorUtils::mix(window, Qt::white, dark ? 0.055 : 0.7);
    well = KColorUtils::mix(window, Qt::black, dark ? 0.22 : 0.055);
    // The text must be readable on both of them.
    qreal fade = 0.45;
    do {
        fade -= 0.03;
        muted = KColorUtils::mix(text, dark ? well : card, qMax(0.0, fade));
    } while (fade > 0 && qMin(KColorUtils::contrastRatio(muted, card), KColorUtils::contrastRatio(muted, well)) < 4.6);
}

QFont smallFont(const QWidget *widget)
{
    QFont font = widget->font();
    font.setPointSizeF(QFontInfo(font).pointSizeF() * 0.9);
    return font;
}

static QFont strongFont(const QWidget *widget)
{
    QFont font = widget->font();
    font.setWeight(QFont::DemiBold);
    return font;
}

void drawSharp(QPainter &p, const QPointF &topLeft, const QImage &image)
{
    const QTransform device = p.deviceTransform();
    p.drawImage(device.inverted().map(QPointF(device.map(topLeft).toPoint())), image);
}

void Picture::draw(QPainter &p, const QPointF &centre)
{
    const qreal ratio = p.device()->devicePixelRatio();
    if (m_maker && (m_image.isNull() || m_image.devicePixelRatio() != ratio)) {
        m_image = m_maker(ratio);
        m_image.setDevicePixelRatio(ratio);
    }
    const QSizeF size = m_image.deviceIndependentSize();
    drawSharp(p, centre - QPointF(size.width(), size.height()) / 2, m_image);
}

Glide::Glide(QWidget *widget)
    : QVariantAnimation(widget)
{
    setEasingCurve(QEasingCurve::OutCubic);
    setStartValue(0.0);
    setEndValue(0.0);
    connect(this, &QVariantAnimation::valueChanged, widget, qOverload<>(&QWidget::update));
}

void Glide::to(qreal target, bool animate)
{
    const auto *widget = static_cast<QWidget *>(parent());
    const qreal start = now();
    stop();
    setDuration(animate && widget->isVisible() ? widget->style()->styleHint(QStyle::SH_Widget_Animation_Duration, nullptr, widget) : 0);
    setStartValue(start);
    setEndValue(target);
    QVariantAnimation::start();
}

static void drawRounded(QPainter &p, const QRectF &rect, qreal radius, const QBrush &brush)
{
    p.setPen(Qt::NoPen);
    p.setBrush(brush);
    p.drawRoundedRect(rect, radius, radius);
}

// The orange frame marks settings that differ from the default, if the user has asked System Settings to show them.
static bool isMarked(const QWidget *widget)
{
    return widget->property("_kde_highlight_neutral").toBool();
}

static void drawRing(QPainter &p, const QRectF &rect, qreal radius, const QWidget *widget, bool marked)
{
    if (!marked && !widget->hasFocus())
        return;
    p.setPen(QPen(widget->hasFocus() ? widget->palette().color(QPalette::Highlight)
                                     : KColorScheme(QPalette::Active, KColorScheme::Window).foreground(KColorScheme::NeutralText).color(), 2));
    p.setBrush(Qt::NoBrush);
    p.drawRoundedRect(rect.adjusted(-2, -2, 2, 2), radius + 2, radius + 2);
}

Button::Button(const QString &text)
{
    setText(text);
    setAttribute(Qt::WA_Hover);   // repaints when the pointer comes and goes
    setFocusPolicy(Qt::TabFocus);
}

void Choice::add(QAbstractButton *button)
{
    button->setParent(this);
    button->setCheckable(true);
    button->setAutoExclusive(true);
    button->setFocusPolicy(Qt::NoFocus);
    connect(button, &QAbstractButton::toggled, this, [this, button, position = m_buttons.size()](bool on) {
        button->setFocusPolicy(on ? Qt::TabFocus : Qt::NoFocus);   // the arrow keys lead from one to the other
        if (on)
            Q_EMIT valueChanged(position);
    });
    m_buttons.append(button);
    if (m_buttons.size() == 1)
        button->setChecked(true);
}

int Choice::value() const
{
    return std::ranges::find_if(m_buttons, &QAbstractButton::isChecked) - m_buttons.begin();
}

void Choice::setValue(int value)
{
    m_buttons.value(value, m_buttons.first())->setChecked(true);
}

namespace
{
class Segment : public Button
{
public:
    using Button::Button;

protected:
    QSize sizeHint() const override
    {
        const QFontMetrics metrics(strongFont(this));
        return {metrics.horizontalAdvance(text()) + 32, metrics.height() + 14};
    }
    void paintEvent(QPaintEvent *) override
    {
        QPainter p(this);
        p.setRenderHint(QPainter::Antialiasing);
        const Tones tones(this);
        const QRectF pill = QRectF(rect()).adjusted(RingRoom, RingRoom, -RingRoom, -RingRoom);
        drawRing(p, pill.adjusted(1, 1, -1, -1), pill.height() / 2 - 1, this, false);
        p.setPen(isChecked() || underMouse() ? tones.text : tones.muted);
        p.setFont(isChecked() ? strongFont(this) : font());
        p.drawText(rect(), Qt::AlignCenter, text());
    }
};

// The minus and plus of a Stepper.
class StepButton : public Button
{
public:
    StepButton(QWidget *parent, const QString &sign) : Button(sign)
    {
        setParent(parent);
        setAutoRepeat(true);
        setFocusPolicy(Qt::NoFocus);
        setCursor(Qt::ArrowCursor);   // not that of the text next to it
    }

protected:
    void paintEvent(QPaintEvent *) override
    {
        QPainter p(this);
        p.setRenderHint(QPainter::Antialiasing);
        const Tones tones(this);
        const QRectF circle = QRectF(rect()).adjusted(3, 3, -3, -3);
        drawRounded(p, circle, circle.height() / 2, isDown() ? tones.well : tones.card);
        p.setPen(QPen(underMouse() ? tones.text : tones.muted, 1.6, Qt::SolidLine, Qt::RoundCap));
        const QPointF centre = circle.center(), right(4, 0), down(0, 4);
        p.drawLine(centre - right, centre + right);
        if (text() == "+"_L1)
            p.drawLine(centre - down, centre + down);
    }
};
}

Segments::Segments(const QString &name, const QStringList &texts)
{
    setAccessibleName(name);
    auto *row = new QHBoxLayout(this);
    row->setContentsMargins({});
    row->setSpacing(0);
    for (const QString &text : texts) {
        auto *segment = new Segment(text);
        add(segment);
        row->addWidget(segment, 1);
    }
    connect(this, &Choice::valueChanged, this, [this](int value) { m_slide.to(value); });
}

void Segments::paintEvent(QPaintEvent *)
{
    QPainter p(this);
    p.setRenderHint(QPainter::Antialiasing);
    const Tones tones(this);
    drawRounded(p, rect(), height() / 2.0, tones.well);
    const qreal step = qreal(width()) / m_buttons.size();
    const QRectF pill = QRectF(step * m_slide.now(), 0, step, height()).adjusted(3, 3, -3, -3);
    drawRounded(p, pill, pill.height() / 2, tones.card);
    if (isMarked(this))
        drawRing(p, pill.adjusted(1, 1, -1, -1), pill.height() / 2 - 1, this, true);
}

QSize Tile::sizeHint() const
{
    return {qMax(pictureSize, QFontMetrics(strongFont(this)).horizontalAdvance(text())) + 12, pictureSize + fontMetrics().height() + 14};
}

void Tile::paintEvent(QPaintEvent *)
{
    QPainter p(this);
    p.setRenderHint(QPainter::Antialiasing);
    const Tones tones(this);
    const QRectF plate = QRectF(rect()).adjusted(1, 1, -1, -1);
    const QColor hover = KColorUtils::mix(tones.well, tones.card, underMouse() ? 0.5 : 0);
    drawRounded(p, plate, 12, isChecked() ? KColorUtils::mix(tones.card, Accent, 0.2) : hover);
    if (isChecked()) {
        p.setPen(QPen(Accent, 2));
        p.setBrush(Qt::NoBrush);
        p.drawRoundedRect(plate, 12, 12);
    }
    picture.draw(p, {width() / 2.0, 6 + pictureSize / 2.0});
    p.setPen(isChecked() || underMouse() ? tones.text : tones.muted);
    p.setFont(isChecked() ? strongFont(this) : font());
    p.drawText(rect().adjusted(0, pictureSize + 6, 0, -6), Qt::AlignCenter, text());
    drawRing(p, plate.adjusted(3, 3, -3, -3), 9, this, isChecked() && isMarked(parentWidget()));
}

QSize RowFace::size(const QWidget *widget) const
{
    const int text = qMax(QFontMetrics(strongFont(widget)).horizontalAdvance(title), QFontMetrics(smallFont(widget)).horizontalAdvance(note));
    // Large fonts need more height than the picture.
    return {WellSize + 14 + text, qMax(WellSize, QFontMetrics(strongFont(widget)).height() + QFontMetrics(smallFont(widget)).height() + 2)};
}

void RowFace::draw(QPainter &p, const QWidget *widget)
{
    const Tones tones(widget);
    const QRectF well(0, (widget->height() - WellSize) / 2.0, WellSize, WellSize);
    drawRounded(p, well, 12, tones.well);
    p.setOpacity(widget->isEnabled() ? 1 : 0.4);
    picture.draw(p, well.center());
    p.setOpacity(1);
    const QFont titleFont = strongFont(widget), noteFont = smallFont(widget);
    const int titleHeight = QFontMetrics(titleFont).height(), noteHeight = QFontMetrics(noteFont).height();
    const QRect text(WellSize + 14, (widget->height() - titleHeight - noteHeight - 2) / 2, widget->width(), titleHeight);
    p.setFont(titleFont);
    p.setPen(tones.text);
    p.drawText(text, Qt::AlignVCenter, title);
    p.setFont(noteFont);
    p.setPen(tones.muted);
    p.drawText(QRect(text.left(), text.bottom() + 3, text.width(), noteHeight), Qt::AlignVCenter, note);
}

SwitchRow::SwitchRow(const QString &title, const QString &note)
    : Button(title)
    , face{title, note, {}}
{
    setAccessibleDescription(note);
    setCheckable(true);
    setSizePolicy(QSizePolicy::Minimum, QSizePolicy::Minimum);
    connect(this, &QAbstractButton::toggled, this, [this](bool on) { m_slide.to(on); });
}

QSize SwitchRow::sizeHint() const
{
    return face.size(this) + QSize(16 + SwitchWidth + RingRoom, 0);
}

void SwitchRow::paintEvent(QPaintEvent *)
{
    QPainter p(this);
    p.setRenderHint(QPainter::Antialiasing);
    face.draw(p, this);

    const Tones tones(this);
    const QRectF track(width() - SwitchWidth - RingRoom, (height() - SwitchHeight) / 2.0, SwitchWidth, SwitchHeight);
    const QColor off = KColorUtils::mix(tones.card, tones.text, underMouse() ? 0.42 : 0.34);
    drawRounded(p, track, SwitchHeight / 2.0, KColorUtils::mix(off, isEnabled() ? Accent : off, m_slide.now()));
    const QPointF knob(track.left() + SwitchHeight / 2.0 + m_slide.now() * (SwitchWidth - SwitchHeight), track.center().y());
    p.setBrush(QColor(0, 0, 0, 40));
    p.drawEllipse(knob + QPointF(0, 1), 8.5, 8.5);
    p.setBrush(Qt::white);
    p.drawEllipse(knob, 8, 8);
    drawRing(p, track, SwitchHeight / 2.0, this, isMarked(this));
}

Row::Row(const QString &title, const QString &note, QWidget *control)
    : face{title, note, {}}
{
    control->setAccessibleDescription(note);
    auto *row = new QHBoxLayout(this);
    row->setContentsMargins(face.size(this).width() + 16, 0, 0, 0);
    row->addStretch();
    row->addWidget(control);
    setMinimumHeight(face.size(this).height());
}

void Row::paintEvent(QPaintEvent *)
{
    QPainter p(this);
    p.setRenderHint(QPainter::Antialiasing);
    face.draw(p, this);
}

Slider::Slider(const QString &name)
{
    setAccessibleName(name);
    setOrientation(Qt::Horizontal);
    setFocusPolicy(Qt::StrongFocus);
    setSizePolicy(QSizePolicy::Expanding, QSizePolicy::Fixed);
    connect(this, &QAbstractSlider::rangeChanged, this, [this](int low, int high) { setPageStep(qMax(1, (high - low) / 10)); });
}

void Slider::paintEvent(QPaintEvent *)
{
    QPainter p(this);
    p.setRenderHint(QPainter::Antialiasing);
    const Tones tones(this);
    const int margin = HandleRadius + RingRoom, travel = width() - 2 * margin;
    const QPointF handle(margin + QStyle::sliderPositionFromValue(minimum(), maximum(), value(), travel), height() / 2.0);
    const auto disc = [&](qreal radius) { return QRectF(handle, handle).adjusted(-radius, -radius, radius, radius); };
    const QRectF groove(RingRoom, handle.y() - 2.5, width() - 2 * RingRoom, 5);
    const QColor full = KColorUtils::mix(tones.card, tones.text, isEnabled() ? 0.72 : 0.3);
    drawRounded(p, groove, 2.5, KColorUtils::mix(tones.card, tones.text, 0.16));
    drawRounded(p, QRectF(groove.topLeft(), QSizeF(handle.x() - RingRoom, 5)), 2.5, full);
    drawRounded(p, disc(HandleRadius), HandleRadius, full);
    drawRounded(p, disc(isSliderDown() ? 3.5 : 5), 5, tones.card);
    drawRing(p, disc(HandleRadius), HandleRadius, this, isMarked(this));
}

void Slider::mousePressEvent(QMouseEvent *event)
{
    if (event->button() != Qt::LeftButton)
        return event->ignore();
    setSliderDown(true);
    mouseMoveEvent(event);
}

void Slider::mouseMoveEvent(QMouseEvent *event)
{
    const int margin = HandleRadius + RingRoom;
    if (isSliderDown())
        setValue(QStyle::sliderValueFromPosition(minimum(), maximum(), event->pos().x() - margin, width() - 2 * margin));
}

void Slider::mouseReleaseEvent(QMouseEvent *event)
{
    setSliderDown(isSliderDown() && event->button() != Qt::LeftButton);
    update();
}

Stepper::Stepper(const QString &name)
    : m_less(new StepButton(this, u"-"_s))
    , m_more(new StepButton(this, u"+"_s))
{
    setAccessibleName(name);
    setButtonSymbols(NoButtons);
    setFrame(false);
    setAlignment(Qt::AlignCenter);
    QPalette clear;
    clear.setColor(QPalette::Base, Qt::transparent);   // the pill below shows through
    lineEdit()->setPalette(clear);
    lineEdit()->setAccessibleName(name);
    connect(m_less, &QAbstractButton::clicked, this, &QSpinBox::stepDown);
    connect(m_more, &QAbstractButton::clicked, this, &QSpinBox::stepUp);
}

void Stepper::stepBy(int steps)
{
    QSpinBox::stepBy(steps);
    lineEdit()->deselect();   // QSpinBox marks the number after every step
}

QSize Stepper::sizeHint() const
{
    const int height = fontMetrics().height() + 14;
    return {fontMetrics().horizontalAdvance(textFromValue(maximum()) + suffix()) + 2 * height + 16, height};
}

void Stepper::focusInEvent(QFocusEvent *event)
{
    QSpinBox::focusInEvent(event);
    // Breeze is about to put its square focus frame around this.
    QMetaObject::invokeMethod(this, [this] {
        for (auto *frame : window()->findChildren<QFocusFrame *>())
            if (frame->widget() == this)
                frame->setWidget(nullptr);
    }, Qt::QueuedConnection);
}

void Stepper::paintEvent(QPaintEvent *)
{
    QPainter p(this);
    p.setRenderHint(QPainter::Antialiasing);
    const QRectF pill = QRectF(rect()).adjusted(1, 1, -1, -1);
    drawRounded(p, pill, pill.height() / 2, Tones(this).well);
    drawRing(p, pill.adjusted(2, 2, -2, -2), pill.height() / 2 - 2, this, isMarked(this));
}

void Stepper::resizeEvent(QResizeEvent *event)
{
    QSpinBox::resizeEvent(event);
    m_less->setGeometry(0, 0, height(), height());
    m_more->setGeometry(width() - height(), 0, height(), height());
    lineEdit()->setGeometry(height(), 0, width() - 2 * height(), height());
}

ColorPill::ColorPill(const QString &name)
    : Button(name)
{
    connect(this, &QAbstractButton::clicked, this, &ColorPill::choose);
}

void ColorPill::setColor(const QColor &color)
{
    if (color == m_color || !color.isValid())
        return;
    m_color = color;
    setAccessibleDescription(color.name());
    update();
    Q_EMIT colorChanged(color);
}

void ColorPill::choose()
{
    auto *dialog = new QColorDialog(m_color, this);
    dialog->setAttribute(Qt::WA_DeleteOnClose);
    dialog->setWindowTitle(text());
    connect(dialog, &QColorDialog::currentColorChanged, this, &ColorPill::setColor);
    connect(dialog, &QDialog::rejected, this, [this, before = m_color] { setColor(before); });
    dialog->open();
}

QSize ColorPill::sizeHint() const
{
    return {fontMetrics().horizontalAdvance(text()) + 48, fontMetrics().height() + 8};
}

void ColorPill::paintEvent(QPaintEvent *)
{
    QPainter p(this);
    p.setRenderHint(QPainter::Antialiasing);
    const Tones tones(this);
    const QRectF pill = QRectF(rect()).adjusted(1, 1, -1, -1);
    drawRounded(p, pill, pill.height() / 2, KColorUtils::mix(tones.well, tones.card, underMouse() ? 0.5 : 0));
    p.setPen(QPen(KColorUtils::mix(tones.card, tones.text, 0.3), 1));
    p.setBrush(isEnabled() ? QBrush(m_color) : Qt::NoBrush);
    p.drawEllipse(QPointF(pill.left() + pill.height() / 2, pill.center().y()), 8, 8);
    p.setPen(tones.text);
    p.drawText(pill.adjusted(pill.height() / 2 + 14, 0, 0, 0), Qt::AlignVCenter, text());
    drawRing(p, pill.adjusted(2, 2, -2, -2), pill.height() / 2 - 2, this, isMarked(this));
}

QSize Chip::sizeHint() const
{
    return {QFontMetrics(strongFont(this)).horizontalAdvance(text()) + 16, fontMetrics().height() + 12};
}

void Chip::paintEvent(QPaintEvent *)
{
    QPainter p(this);
    p.setRenderHint(QPainter::Antialiasing);
    const Tones tones(this);
    const QRectF pill = QRectF(rect()).adjusted(1, 1, -1, -1);
    const QColor rest = KColorUtils::mix(tones.card, tones.well, isDown() ? 0.7 : underMouse() ? 0 : 0.35);
    drawRounded(p, pill, pill.height() / 2, isChecked() ? Accent : rest);
    p.setPen(isChecked() ? OnAccent : tones.text);
    p.setFont(isChecked() ? strongFont(this) : font());
    p.drawText(rect(), Qt::AlignCenter, text());
    drawRing(p, pill.adjusted(2, 2, -2, -2), pill.height() / 2 - 2, this, false);
}

void Card::paintEvent(QPaintEvent *)
{
    QPainter p(this);
    p.setRenderHint(QPainter::Antialiasing);
    drawRounded(p, rect(), 16, Tones(this).card);
}
}
