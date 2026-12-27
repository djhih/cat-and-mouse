// SPDX-FileCopyrightText: 2026 Cat and Mouse contributors
// SPDX-License-Identifier: GPL-2.0-or-later
#pragma once
// The rounded controls of the settings page. Behaviour, keyboard handling and accessibility come from the abstract Qt
// classes. Not from QCheckBox, QSlider and so on, because Breeze puts its own focus frame on those, in another shape.
//
// KConfigDialogManager finds the value of a widget through the USER property of its class, and remembers it by the name of
// the class for the whole process. That includes the settings pages of others, hence the namespace.
#include <QAbstractButton>
#include <QAbstractSlider>
#include <QSpinBox>
#include <QVariantAnimation>
#include <functional>

namespace CatAndMouse
{
inline constexpr QColor Accent(0xf2, 0xa5, 0x1f);     // the amber of the artwork: for what is chosen or switched on
inline constexpr QColor OnAccent(0x24, 0x1a, 0x0a);

// Everything else is derived from the palette, so that any colour scheme works.
struct Tones {
    explicit Tones(const QWidget *widget);
    QColor card;    // a little lighter than the window
    QColor well;    // a little darker than the window; the light rim of the cats shows up on it
    QColor text;
    QColor muted;   // for explanations, as pale as good readability allows
};
QFont smallFont(const QWidget *widget);

// An image for the resolution of the screen it is shown on, made when it is first needed.
class Picture
{
public:
    using Maker = std::function<QImage(qreal ratio)>;
    void set(const Maker &maker)   // the widget has to be updated by the caller
    {
        m_maker = maker;
        m_image = {};
    }
    void draw(QPainter &p, const QPointF &centre);

private:
    Maker m_maker;
    QImage m_image;
};
// Without resampling, which takes whole physical pixels even at a scale of 1.25.
void drawSharp(QPainter &p, const QPointF &topLeft, const QImage &image);

// A number on its way to a new value. Follows the animation speed chosen in System Settings.
class Glide : public QVariantAnimation
{
public:
    explicit Glide(QWidget *widget);
    void to(qreal target, bool animate = true);
    qreal now() const { return currentValue().toReal(); }
};

// What all buttons here have in common.
class Button : public QAbstractButton
{
public:
    explicit Button(const QString &text);
};

// One of several buttons. The value is the position of the chosen one, as in the choices of catandmouse.kcfg.
class Choice : public QWidget
{
    Q_OBJECT
    Q_PROPERTY(int value READ value WRITE setValue NOTIFY valueChanged USER true)
public:
    void add(QAbstractButton *button);   // the layout is up to the caller
    int value() const;
    void setValue(int value);            // chooses the first button if there is none for the value
Q_SIGNALS:
    void valueChanged(int value);

protected:
    QList<QAbstractButton *> m_buttons;
};

// Texts in a pill, with a lighter pill around the chosen one.
class Segments : public Choice
{
public:
    Segments(const QString &name, const QStringList &texts);

protected:
    void paintEvent(QPaintEvent *) override;

private:
    Glide m_slide{this};
};

// A picture with a name below.
class Tile : public Button
{
public:
    Tile(const QString &name, int pictureSize) : Button(name), pictureSize(pictureSize) {}
    const int pictureSize;
    Picture picture;

protected:
    QSize sizeHint() const override;
    void paintEvent(QPaintEvent *) override;
};

// The left part of a row: a picture, a title and one line that explains it.
struct RowFace {
    static constexpr int WellSize = 56, PictureSize = 48;
    QString title, note;
    Picture picture;
    QSize size(const QWidget *widget) const;
    void draw(QPainter &p, const QWidget *widget);
};

// A row with a switch at its end. A click anywhere in the row works.
class SwitchRow : public Button
{
public:
    SwitchRow(const QString &title, const QString &note);
    RowFace face;

protected:
    QSize sizeHint() const override;
    void paintEvent(QPaintEvent *) override;

private:
    Glide m_slide{this};
};

// The same row for another control.
class Row : public QWidget
{
public:
    Row(const QString &title, const QString &note, QWidget *control);
    RowFace face;

protected:
    void paintEvent(QPaintEvent *) override;
};

class Slider : public QAbstractSlider
{
public:
    explicit Slider(const QString &name);

protected:
    QSize sizeHint() const override { return {120, 24}; }
    void paintEvent(QPaintEvent *) override;
    void mousePressEvent(QMouseEvent *event) override;
    void mouseMoveEvent(QMouseEvent *event) override;
    void mouseReleaseEvent(QMouseEvent *) override;
    void sliderChange(SliderChange) override { update(); }
};

// A number between a minus and a plus. The buttons are only for the mouse, the arrow keys do the same.
class Stepper : public QSpinBox
{
public:
    explicit Stepper(const QString &name);
    void stepBy(int steps) override;

protected:
    QSize sizeHint() const override;
    void focusInEvent(QFocusEvent *event) override;
    void paintEvent(QPaintEvent *) override;
    void resizeEvent(QResizeEvent *event) override;

private:
    QAbstractButton *m_less, *m_more;
};

// A colour and its name. The page follows while the user is still choosing in the colour dialog.
class ColorPill : public Button
{
    Q_OBJECT
    Q_PROPERTY(QColor color READ color WRITE setColor NOTIFY colorChanged USER true)
public:
    explicit ColorPill(const QString &name);
    QColor color() const { return m_color; }
    void setColor(const QColor &color);
Q_SIGNALS:
    void colorChanged(const QColor &color);

protected:
    QSize sizeHint() const override;
    void paintEvent(QPaintEvent *) override;

private:
    void choose();
    QColor m_color;
};

class Chip : public Button
{
public:
    using Button::Button;
    QSize sizeHint() const override;

protected:
    void paintEvent(QPaintEvent *) override;
};

// The rounded background of a group.
class Card : public QWidget
{
protected:
    void paintEvent(QPaintEvent *) override;
};
}
