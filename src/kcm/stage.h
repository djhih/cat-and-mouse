// SPDX-FileCopyrightText: 2026 Cat and Mouse contributors
// SPDX-License-Identifier: GPL-2.0-or-later
#pragma once
// The cat on its turntable: shows the chosen look, plays the poses and can be turned around.
#include "../core/core.h"
#include "controls.h"
#include <QBasicTimer>

namespace CatAndMouse
{
// Draws every picture of this page.
Cat::Actor &artist();

// One still cat in the most telling moment of a pose, cut to its outline. For tiles and rows.
QImage portrait(Cat::Pose pose, const Cat::Palette &palette, int size, qreal ratio);
// Its face, which is where the drawing styles differ.
QImage closeUp(const Cat::Palette &palette, int size, qreal ratio);

class Stage : public QWidget
{
public:
    Stage();
    void setLook(const Cat::Palette &palette);
    void setSize(int size);
    void setDot(int diameter, const QColor &color);   // 0: no dot
    void play(Cat::Pose pose);

protected:
    void paintEvent(QPaintEvent *) override;
    void mousePressEvent(QMouseEvent *event) override;
    void mouseMoveEvent(QMouseEvent *event) override;
    void mouseReleaseEvent(QMouseEvent *event) override;
    void keyPressEvent(QKeyEvent *event) override;
    void timerEvent(QTimerEvent *event) override;
    void showEvent(QShowEvent *) override { startTimer(); }
    void hideEvent(QHideEvent *) override { m_timer.stop(); }

private:
    Cat::Facing facing() const;
    void drawCat(QPainter &p, const QPointF &topLeft, qreal size);
    void perform(int act);   // -1: a quiet mix
    void turn(qreal degrees, bool settle);
    void startTimer();
    void showFrame();

    QList<Chip *> m_chips;
    Cat::Palette m_palette;
    int m_size = Cat::Canvas, m_dot = 0;
    QColor m_dotColor;
    int m_act = -1, m_step = 0, m_frame = 0;
    Glide m_angle{this};   // of the turntable, 45 degrees for each facing
    qreal m_dragStart = 0;
    QPoint m_pressed;
    QBasicTimer m_timer;
};
}
