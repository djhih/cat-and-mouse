// SPDX-FileCopyrightText: 2026 Cat and Mouse contributors
// SPDX-License-Identifier: GPL-2.0-or-later
#pragma once
#include "../core/core.h"
#include "crashguard.h"
#include "cursorkind.h"
#include "effect/effect.h"
#include "input_event_spy.h"
#include <QElapsedTimer>
#include <QSet>
#include <QTimer>
#include <memory>

namespace KWin
{
class Cursor;
class CursorItem;
class ImageItem;
class Item;

class CatAndMouseEffect : public Effect, public InputEventSpy
{
    Q_OBJECT
public:
    CatAndMouseEffect();
    ~CatAndMouseEffect() override;
    static bool supported();

    void reconfigure(ReconfigureFlags flags) override;
    bool isActive() const override { return false; }   // everything is a scene item; the paint chain is not needed
    QString debug(const QString &parameter) const override;

    void pointerMotion(PointerMotionEvent *event) override;
    void pointerButton(PointerButtonEvent *event) override;
    void pointerAxis(PointerAxisEvent *event) override;
    void touchDown(TouchDownEvent *event) override;

private Q_SLOTS:
    void osdProgress(const QString &icon, int value, int maximum, const QString &text);
    void osdText(const QString &icon, const QString &text);

private:
    QString pauseReason() const;
    void refreshActive();
    void setActive(bool active);
    void queueUpdate();
    void update();
    void watchPointerConstraints();
    bool busy() const { return m_kind == CursorKind::Busy || !m_launching.isEmpty(); }
    void pauseShakeCursor();
    void resumeShakeCursor();

    void volumeChanged(qreal fraction);
    void animate();
    void drawCat();
    void drawMarker();

    CrashGuard m_crashGuard;            // first, so that it outlives the teardown of everything else
    Cursor *const m_cursor;
    CursorClassifier m_classifier;
    CursorKind m_kind = CursorKind::Arrow;
    std::unique_ptr<QObject> m_constraintWatch;

    std::unique_ptr<Item> m_root;       // parent of the two items below
    std::unique_ptr<ImageItem> m_cat, m_dot;
    std::unique_ptr<CursorItem> m_shape;

    Cat::Actor m_actor;
    Cat::Output m_output;
    Cat::Palette m_palette;
    std::pair<quint64, int> m_shown;    // key and size of the picture of the cat
    QColor m_dotColor;

    QSet<QString> m_launching;          // programs that have not opened a window yet
    QTimer m_launchTimeout;

    QElapsedTimer m_clock;
    QTimer m_timer;
    bool m_enabled = true;              // changed by the shortcut
    bool m_touch = false;               // the last input came from a touch screen
    bool m_active = false;              // the cat is drawn and the real pointer is hidden
    bool m_shakePaused = false;
    bool m_updateQueued = false;
    bool m_cursorChanged = true;        // since m_kind was determined
};
}
