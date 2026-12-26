// SPDX-FileCopyrightText: 2026 Cat and Mouse contributors
// SPDX-License-Identifier: GPL-2.0-or-later
#include "catandmouse.h"
#include "catandmouseconfig.h"
#include "config-kwin.h"
#include "core/output.h"
#include "cursor.h"
#include "effect/effecthandler.h"
#include "effect/effectwindow.h"
#include "input_event.h"
#include "pointer_input.h"
#include "scene/cursoritem.h"
#include "scene/imageitem.h"
#include "scene/workspacescene.h"
#include "virtualdesktops.h"
#include "wayland/pointer.h"
#include "wayland/pointerconstraints_v1.h"
#include "wayland/seat.h"
#include "wayland/surface.h"
#include "wayland_server.h"
#include "window.h"
#include "workspace.h"
#include <KConfigGroup>
#include <KGlobalAccel>
#include <QAction>
#include <QDBusConnection>
#include <QJsonArray>
#include <QJsonDocument>
#include <QJsonObject>
#include <QLoggingCategory>
#include <ranges>

Q_LOGGING_CATEGORY(CATANDMOUSE, "kwin_effect_catandmouse", QtWarningMsg)

using namespace Qt::StringLiterals;
using namespace std::chrono_literals;

namespace KWin
{
static constexpr auto LaunchTimeout = 5s;         // as long as Plasma's own launch feedback
static const QString ShakeCursor = u"shakecursor"_s;

static qreal scaleAt(const QPointF &position)
{
    const LogicalOutput *output = workspace()->outputAt(position);
    return output ? output->scale() : 1;
}

// Whether the application window on top of the pointer's screen is fullscreen. Panels, dialogs and notifications in
// front of it do not count, another ordinary window does: then the user has switched away from it.
static bool fullscreenUnder(const QPointF &pointer)
{
    LogicalOutput *output = workspace()->outputAt(pointer);
    if (!output) {
        return false;
    }
    for (const Window *window : workspace()->stackingOrder() | std::views::reverse) {
        if (window->isShown() && window->isOnCurrentDesktop() && window->isOnCurrentActivity() && window->isOnOutput(output)
            && (window->isFullScreen() || window->isNormalWindow())) {
            return window->isFullScreen();
        }
    }
    return false;
}

CatAndMouseEffect::CatAndMouseEffect()
    : m_cursor(Cursors::self()->mouse())
    , m_root(std::make_unique<Item>(effects->scene()->overlayItem()))
    , m_cat(std::make_unique<ImageItem>(m_root.get()))
    , m_dot(std::make_unique<ImageItem>(m_root.get()))
    , m_shape(std::make_unique<CursorItem>(effects->scene()->overlayItem()))
{
    // Above the icon of a drag and drop, like the real pointer. The shape is not a child of the root although it belongs
    // to the cat: KWin tells a program that its cursor was painted only if the middle of every parent is on the same
    // screen. At the edge of a screen the cat would move the middle of the root to the next one.
    for (Item *item : {m_root.get(), static_cast<Item *>(m_shape.get())}) {
        item->setZ(1);
        item->setVisible(false);
    }
    m_clock.start();
    m_timer.setSingleShot(true);
    connect(&m_timer, &QTimer::timeout, this, &CatAndMouseEffect::animate);

    // Everything that can change pauseReason() without pointer input.
    const auto updateOn = [this](auto *sender, auto signal) { connect(sender, signal, this, &CatAndMouseEffect::queueUpdate); };
    updateOn(effects, &EffectsHandler::screenLockingChanged);
    updateOn(input(), &InputRedirection::hasPointerChanged);
    updateOn(Cursors::self(), &Cursors::currentCursorChanged);
    updateOn(workspace(), &Workspace::outputsChanged);
    updateOn(workspace(), &Workspace::stackingOrderChanged);
    updateOn(workspace(), &Workspace::windowMinimizedChanged);
    updateOn(workspace(), &Workspace::currentDesktopChanged);
    updateOn(workspace(), &Workspace::currentActivityChanged);
    updateOn(workspace(), &Workspace::showingDesktopChanged);
    const auto watchWindow = [updateOn](Window *window) {
        updateOn(window, &Window::fullScreenChanged);
        updateOn(window, &Window::outputChanged);
    };
    std::ranges::for_each(workspace()->windows(), watchWindow);
    connect(workspace(), &Workspace::windowAdded, this, watchWindow);
    connect(m_cursor, &Cursor::cursorChanged, this, [this] {
        m_cursorChanged = true;
        queueUpdate();
    });
    connect(waylandServer()->seat()->pointer(), &PointerInterface::focusedSurfaceChanged,
            this, &CatAndMouseEffect::watchPointerConstraints, Qt::QueuedConnection);

    // KWin shows the bouncing icon of a starting program only next to the real pointer, so the cat waits for it instead.
    m_launchTimeout.setSingleShot(true);
    m_launchTimeout.setInterval(LaunchTimeout);
    connect(effects, &EffectsHandler::startupAdded, this, [this](const QString &id) {
        m_launching.insert(id);
        m_launchTimeout.start();
        queueUpdate();
    });
    connect(effects, &EffectsHandler::startupRemoved, this, [this](const QString &id) {
        m_launching.remove(id);
        queueUpdate();
    });
    connect(&m_launchTimeout, &QTimer::timeout, this, [this] {
        m_launching.clear();
        queueUpdate();
    });

    // Plasma announces every volume change here, whoever made it. No sender is named so that other shells work too.
    QDBusConnection bus = QDBusConnection::sessionBus();
    bus.connect({}, u"/org/kde/osdService"_s, u"org.kde.osdService"_s, u"osdProgress"_s, this, SLOT(osdProgress(QString, int, int, QString)));
    bus.connect({}, u"/org/kde/osdService"_s, u"org.kde.osdService"_s, u"osdText"_s, this, SLOT(osdText(QString, QString)));

    auto *toggle = new QAction(u"切換貓咪"_s, this);
    toggle->setObjectName(u"Toggle the Cat"_s);
    KGlobalAccel::self()->setGlobalShortcut(toggle, QList<QKeySequence>());
    connect(toggle, &QAction::triggered, this, [this] {
        m_enabled = !m_enabled;
        refreshActive();
        animate();
        queueUpdate();   // for the shake effect
    });

    // The settings object outlives the effect, and creating it again would only log a complaint.
    [[maybe_unused]] static const bool created = (CatAndMouseConfig::instance(effects->config()), true);
    reconfigure(ReconfigureAll);
    QMetaObject::invokeMethod(this, &CatAndMouseEffect::watchPointerConstraints, Qt::QueuedConnection);

    // Last, so that no event reaches a half-built object.
    input()->installInputEventSpy(this);
}

CatAndMouseEffect::~CatAndMouseEffect()
{
    setActive(false);
    resumeShakeCursor();
}

bool CatAndMouseEffect::supported()
{
    if (!effects->isOpenGLCompositing()) {
        return false;
    }
    if (CrashGuard::tripped()) {
        qCWarning(CATANDMOUSE, "Not loading: KWin crashed twice in a row shortly after this effect was loaded. Delete %s to try again.",
                  qUtf8Printable(CrashGuard::path()));
        return false;
    }
    return true;
}

void CatAndMouseEffect::reconfigure(ReconfigureFlags)
{
    using Config = CatAndMouseConfig;
    Config::self()->read();
    const auto coat = Cat::Coat(Config::palette());
    m_palette = Cat::builtinPalette(coat, Config::style() == Config::EnumStyle::Inked);
    if (coat == Cat::Coat::Custom) {
        m_palette.fur = Config::furColor().rgb();
        m_palette.patch = Config::patchColor().rgb();
        m_palette.eye = Config::eyeColor().rgb();
    }
    m_shown = {};   // the key of a picture says nothing about the palette
    m_actor.setSettings({
        .size = Config::size(),
        .sleepAfterMs = Config::sleepAfter() * 1000,
        .clicks = Config::reactClicks(),
        .scroll = Config::reactScroll(),
        .shake = Config::reactShake(),
        .purr = Config::reactPurr(),
        .volume = Config::reactVolume(),
        .busy = Config::reactBusy(),
    });
    queueUpdate();
}

// The one place that decides whether the cat replaces the pointer. Empty: it does.
QString CatAndMouseEffect::pauseReason() const
{
    if (m_actor.failed()) {
        return u"internal error"_s;
    }
    if (!m_enabled) {
        return u"toggled off"_s;
    }
    if (waylandServer()->isScreenLocked()) {
        return u"screen locked"_s;
    }
    if (input()->isSelectingWindow()) {   // or a pixel: the colour picker would pick the marker
        return u"KWin is selecting"_s;
    }
    if (!input()->hasPointer()) {
        return u"no pointer device"_s;
    }
    if (m_touch) {
        return u"touch screen"_s;
    }
    if (Cursors::self()->currentCursor() != m_cursor) {
        return u"tablet"_s;
    }
    if (input()->pointer()->isConstrained()) {
        return u"pointer captured"_s;
    }
    if (m_kind == CursorKind::Blank) {
        return u"cursor hidden by application"_s;
    }
    if (CatAndMouseConfig::pauseInFullscreen() && fullscreenUnder(m_cursor->pos())) {
        return u"fullscreen window"_s;
    }
    return {};
}

void CatAndMouseEffect::refreshActive()
{
    setActive(pauseReason().isEmpty());
}

// The only place that hides or shows the real pointer. KWin counts these calls, so they have to balance.
void CatAndMouseEffect::setActive(bool active)
{
    if (active == m_active) {
        return;
    }
    m_active = active;
    if (active) {
        effects->hideCursor();
        m_actor.reset(m_cursor->pos(), m_clock.elapsed());
        m_actor.setBusy(busy(), m_clock.elapsed());
    } else {
        effects->showCursor();
        m_timer.stop();
    }
    m_root->setVisible(active);
    m_shape->setVisible(active);
}

// Later, because KWin is often still in the middle of the change, or going through its list of effects, of which update()
// can unload one. Only once, because a program can send new cursors faster than they can be looked at.
void CatAndMouseEffect::queueUpdate()
{
    if (!std::exchange(m_updateQueued, true)) {
        QMetaObject::invokeMethod(this, &CatAndMouseEffect::update, Qt::QueuedConnection);
    }
}

void CatAndMouseEffect::update()
{
    m_updateQueued = false;
    if (std::exchange(m_cursorChanged, false)) {
        m_kind = m_classifier.classify(m_cursor->source());
    }
    pauseShakeCursor();
    refreshActive();
    m_actor.setBusy(busy(), m_clock.elapsed());
    animate();
}

void CatAndMouseEffect::watchPointerConstraints()
{
    m_constraintWatch = std::make_unique<QObject>();   // drops the connections to the previous surface
    if (const SurfaceInterface *surface = waylandServer()->seat()->focusedPointerSurface()) {
        const auto again = [this] { QMetaObject::invokeMethod(this, &CatAndMouseEffect::watchPointerConstraints, Qt::QueuedConnection); };
#if PROJECT_VERSION_MINOR < 8
        connect(surface, &SurfaceInterface::pointerConstraintsChanged, m_constraintWatch.get(), again);
#else
        for (const auto signal : {&SurfaceInterface::lockedPointerRegionChanged, &SurfaceInterface::confinedPointerRegionChanged,
                                  &SurfaceInterface::pointerConfinementChangedWithoutCommit}) {
            connect(surface, signal, m_constraintWatch.get(), again);
        }
#endif
        if (const auto *lock = surface->lockedPointer()) {
            connect(lock, &LockedPointerV1Interface::lockedChanged, m_constraintWatch.get(), again);
        }
        if (const auto *confinement = surface->confinedPointer()) {
            connect(confinement, &ConfinedPointerV1Interface::confinedChanged, m_constraintWatch.get(), again);
        }
    }
    update();
}

// KWin's own effect enlarges the real pointer when it is shaken, which would show it next to the dizzy cat. When the
// shortcut has switched the cat off, it is useful again. It is only unloaded in memory; the user's configuration stays
// as it is. Must not run while KWin delivers input or goes through its effects. Doing this on every update() also
// catches the effect when it is loaded after this one.
void CatAndMouseEffect::pauseShakeCursor()
{
    if (!m_enabled || !CatAndMouseConfig::pauseShakeCursor()) {
        resumeShakeCursor();
    } else if (effects->isEffectLoaded(ShakeCursor)) {
        m_shakePaused = true;
        effects->unloadEffect(ShakeCursor);
    }
}

// Also runs in the destructor, when KWin is changing its list of effects or shutting down. The queued call then happens
// after the change, or never if KWin's effects system is gone by then.
void CatAndMouseEffect::resumeShakeCursor()
{
    if (!std::exchange(m_shakePaused, false)) {
        return;
    }
    // The user may have switched it off in the settings in the meantime.
    if (effects->config()->group(u"Plugins"_s).readEntry(ShakeCursor + "Enabled"_L1, true)) {
        QMetaObject::invokeMethod(effects, "loadEffect", Qt::QueuedConnection, Q_ARG(QString, ShakeCursor));
    }
}

void CatAndMouseEffect::pointerMotion(PointerMotionEvent *event)
{
    m_touch = m_touch && event->warp;
    refreshActive();
    m_actor.pointerMoved(event->position, event->warp, m_clock.elapsed());
    animate();
}

void CatAndMouseEffect::pointerButton(PointerButtonEvent *event)
{
    m_touch = false;
    refreshActive();
    if (event->state == PointerButtonState::Pressed) {
        m_actor.buttonPressed(event->button, m_clock.elapsed());
    } else {
        m_actor.buttonReleased(event->button, m_clock.elapsed());
    }
    animate();
}

void CatAndMouseEffect::pointerAxis(PointerAxisEvent *event)
{
    m_touch = false;
    refreshActive();
    m_actor.scrolled(event->orientation, event->delta, m_clock.elapsed());
    animate();
}

void CatAndMouseEffect::touchDown(TouchDownEvent *)
{
    m_touch = true;
    refreshActive();
}

// The microphone uses other icons, and so do the volumes of single media players.
void CatAndMouseEffect::osdProgress(const QString &icon, int value, int maximum, const QString &)
{
    if (icon.startsWith("audio-volume-"_L1)) {
        volumeChanged(maximum > 0 ? qreal(value) / maximum : 0);
    }
}

// Zero volume and mute are announced as a text.
void CatAndMouseEffect::osdText(const QString &icon, const QString &)
{
    if (icon == "audio-volume-muted"_L1) {
        volumeChanged(0);
    }
}

void CatAndMouseEffect::volumeChanged(qreal fraction)
{
    m_actor.volumeChanged(fraction, m_clock.elapsed());
    animate();
}

void CatAndMouseEffect::animate()
{
    if (!m_active) {
        return;
    }
    m_output = m_actor.advance(m_clock.elapsed());
    drawCat();
    drawMarker();
    if (m_actor.failed()) {   // in any of the three; without a picture there has to be a pointer
        qCWarning(CATANDMOUSE, "The core has failed. The cat stays away until the effect is loaded again.");
        return refreshActive();
    }
    if (m_output.nextTickMs >= 0) {
        m_timer.start(m_output.nextTickMs);
    } else {
        m_timer.stop();
    }
}

// Images are drawn at the resolution of the screen and placed on whole physical pixels. Pointer position and anchor are
// rounded separately, so the cat cannot jitter against the marker on a fractional scale.
void CatAndMouseEffect::drawCat()
{
    const qreal scale = scaleAt(m_output.position());
    const int pixels = qRound(CatAndMouseConfig::size() * scale);
    if (const std::pair wanted(m_output.key, pixels); wanted != m_shown) {
        m_shown = wanted;
        m_cat->setImage(m_actor.render(m_output.picture, m_palette, pixels));
    }
    m_cat->setSize(QSizeF(pixels, pixels) / scale);
    const QPoint anchor = (m_output.anchor() * pixels / Cat::Canvas).toPoint();
    m_cat->setPosition(QPointF((m_output.position() * scale).toPoint() - anchor) / scale);
}

void CatAndMouseEffect::drawMarker()
{
    const QPointF pointer = m_cursor->pos();
    const qreal scale = scaleAt(pointer);
    const int pixels = qRound(CatAndMouseConfig::dotSize() * scale) | 1;   // odd, so that there is a middle pixel to put on the hotspot
    if (m_dot->image().width() != pixels || m_dotColor != CatAndMouseConfig::dotColor()) {
        m_dotColor = CatAndMouseConfig::dotColor();
        m_dot->setImage(m_actor.renderDot(pixels, m_dotColor));
    }
    m_dot->setSize(QSizeF(pixels, pixels) / scale);
    m_dot->setPosition(QPointF((pointer * scale).toPoint() - QPoint(pixels / 2, pixels / 2)) / scale);
    m_shape->setPosition(pointer);
    const bool shape = m_kind == CursorKind::Special && CatAndMouseConfig::showShapes();
    // Transparent rather than hidden: Xwayland sends the next cursor picture only after KWin has reported the last one
    // as painted, and KWin does not do that for hidden items. The program would be stuck with one cursor for ever.
    m_shape->setOpacity(shape);
    m_dot->setVisible(!shape && CatAndMouseConfig::showDot());
}

// For bug reports and the tests: busctl --user call org.kde.KWin /Effects org.kde.kwin.Effects debug ss catandmouse ""
QString CatAndMouseEffect::debug(const QString &) const
{
    const auto box = [](const Item *item) {
        return QJsonArray{item->position().x(), item->position().y(), item->size().width(), item->size().height()};
    };
    return QString::fromUtf8(QJsonDocument(QJsonObject{
        {u"paused"_s, pauseReason()},
        {u"active"_s, m_active},
        {u"pose"_s, int(m_output.picture.pose)},
        {u"frame"_s, m_output.picture.frame},
        {u"facing"_s, int(m_output.picture.facing)},
        {u"loudness"_s, m_output.picture.loudness},
        {u"tail"_s, m_output.picture.tail},
        {u"spinner"_s, m_output.picture.spinner},
        {u"nextTickMs"_s, m_timer.isActive() ? m_timer.interval() : -1},
        {u"cat"_s, box(m_cat.get())},
        {u"catPixels"_s, m_cat->image().width()},
        {u"marker"_s, m_shape->opacity() > 0 ? u"shape"_s : m_dot->isVisible() ? u"dot"_s : QString()},
        {u"dot"_s, box(m_dot.get())},
        {u"dotPixels"_s, m_dot->image().width()},
        {u"shape"_s, box(m_shape.get())},
        {u"shakeCursorPaused"_s, m_shakePaused},
    }).toJson(QJsonDocument::Compact));
}
}

#include "moc_catandmouse.cpp"
