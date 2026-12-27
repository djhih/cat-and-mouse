// SPDX-FileCopyrightText: 2026 Cat and Mouse contributors
// SPDX-License-Identifier: GPL-2.0-or-later
// Settings page. KConfigXT binds every widget named kcfg_<Entry>, so ranges, loading, saving, "Defaults" and the Apply
// button need no code here.
#include "catandmouseconfig.h"
#include "stage.h"
#include <KCModule>
#include <KPluginFactory>
#include <QDBusConnection>
#include <QDBusMessage>
#include <QGridLayout>
#include <QLabel>
#include <QPainter>
#include <QPainterPath>
#include <QStackedWidget>

using namespace Qt::StringLiterals;
using namespace CatAndMouse;
using Cat::Pose;

class CatAndMouseEffectConfig : public KCModule
{
    Q_OBJECT
public:
    CatAndMouseEffectConfig(QObject *parent, const KPluginMetaData &data);
    void load() override;
    void save() override;

private:
    void addLooks(QVBoxLayout *page);
    void addStyles(QBoxLayout *card);
    void addCoats(QBoxLayout *card);
    void addReactions(QVBoxLayout *page);
    void addCompatibility(QVBoxLayout *page);
    SwitchRow *addSwitch(QBoxLayout *card, const QString &entry, const QString &title, const QString &note, Pose pose);
    void updateLook();
    void updateDot();

    Stage *m_stage = new Stage;
    Choice *m_style, *m_coat;
    QList<Tile *> m_styles, m_coats;
    ColorPill *m_fur, *m_patch, *m_eyes, *m_dotColor;
    Slider *m_dotSize;
    SwitchRow *m_dot;
    QList<std::pair<Pose, RowFace *>> m_faces;   // of the rows with a cat, which wears the chosen coat
};

template<typename T>
static T *bound(const QString &entry, T *widget)
{
    widget->setObjectName("kcfg_"_L1 + entry);
    return widget;
}

static QVBoxLayout *newPage(QStackedWidget *pages)
{
    auto *column = new QVBoxLayout(new QWidget);
    column->setContentsMargins({});
    column->setSpacing(12);
    pages->addWidget(column->parentWidget());
    return column;
}

static QVBoxLayout *addCard(QVBoxLayout *page, int spacing)
{
    auto *column = new QVBoxLayout(new Card);
    column->setContentsMargins(16, 14, 16, 14);
    column->setSpacing(spacing);
    page->addWidget(column->parentWidget());
    return column;
}

// A slider with its name in front and its value behind it, together in one widget. Returns the layout, for more at the end.
static QBoxLayout *addSlider(QBoxLayout *card, Slider *slider, const QString &unit)
{
    auto *name = new QLabel(slider->accessibleName()), *value = new QLabel;
    name->setMinimumWidth(RowFace::WellSize);
    value->setAlignment(Qt::AlignRight | Qt::AlignVCenter);
    value->setMinimumWidth(value->fontMetrics().horizontalAdvance(u"100"_s + unit));
    const auto show = [value, unit](int number) { value->setText(QString::number(number) + unit); };
    show(slider->value());
    QObject::connect(slider, &QAbstractSlider::valueChanged, value, show);
    auto *row = new QHBoxLayout(new QWidget);
    row->setContentsMargins({});
    row->setSpacing(14);
    row->addWidget(name);
    row->addWidget(slider, 1);
    row->addWidget(value);
    card->addWidget(row->parentWidget());
    return row;
}

// The pointer that programs show over text, as an example of a cursor shape.
static QImage textCursor(qreal ratio)
{
    QImage image(QSize(16, 26) * ratio, QImage::Format_ARGB32_Premultiplied);
    image.fill(Qt::transparent);
    QPainter p(&image);
    p.setRenderHint(QPainter::Antialiasing);
    p.scale(ratio, ratio);
    QPainterPath beam;
    for (const int side : {-1, 1}) {
        beam.moveTo(8 + side * 5, 3);
        beam.quadTo(8, 3, 8, 7);
        beam.lineTo(8, 19);
        beam.quadTo(8, 23, 8 + side * 5, 23);
    }
    for (const auto &[color, width] : {std::pair(Qt::white, 5), std::pair(Qt::black, 2)})
        p.strokePath(beam, QPen(color, width, Qt::SolidLine, Qt::RoundCap, Qt::RoundJoin));
    return image;
}

CatAndMouseEffectConfig::CatAndMouseEffectConfig(QObject *parent, const KPluginMetaData &data)
    : KCModule(parent, data)
{
    auto *pages = new QStackedWidget;
    addLooks(newPage(pages));
    addReactions(newPage(pages));
    addCompatibility(newPage(pages));
    auto *tabs = new Segments(u"設定分類"_s, {u"外觀"_s, u"互動"_s, u"相容性"_s});
    connect(tabs, &Choice::valueChanged, pages, &QStackedWidget::setCurrentIndex);

    auto *right = new QVBoxLayout;
    right->setSpacing(14);
    right->addWidget(tabs);
    right->addWidget(pages, 1);
    auto *page = new QHBoxLayout(widget());
    page->setSpacing(18);
    page->addLayout(right, 1);
    page->insertWidget(0, m_stage);   // last, so that the Tab key reaches the settings before the many poses

    setButtons(Default | Apply);   // there is no handbook for the Help button
    updateLook();
    updateDot();
    KWin::CatAndMouseConfig::instance(u"kwinrc"_s);
    addConfig(KWin::CatAndMouseConfig::self(), widget());
}

void CatAndMouseEffectConfig::addLooks(QVBoxLayout *page)
{
    QBoxLayout *card = addCard(page, 12);
    addStyles(card);
    addCoats(card);
    auto *size = bound(u"Size"_s, new Slider(u"大小"_s));
    addSlider(card, size, u" 像素"_s);
    connect(size, &QAbstractSlider::valueChanged, m_stage, &Stage::setSize);

    card = addCard(page, 10);
    m_dot = bound(u"ShowDot"_s, new SwitchRow(u"中間點"_s, u"標出實際會點到的位置"_s));
    m_dotSize = bound(u"DotSize"_s, new Slider(u"大小"_s));
    m_dotColor = bound(u"DotColor"_s, new ColorPill(u"顏色"_s));
    card->addWidget(m_dot);
    addSlider(card, m_dotSize, u" 像素"_s)->addWidget(m_dotColor);
    m_dotSize->setAccessibleName(u"中間點大小"_s);   // clear without seeing the group around it
    m_dotColor->setAccessibleName(u"中間點顏色"_s);
    auto *shapes = bound(u"ShowShapes"_s, new SwitchRow(u"跟著換形狀"_s, u"移到文字、連結或視窗邊緣時，換成對應的游標"_s));
    shapes->face.picture.set(textCursor);
    card->addWidget(shapes);
    connect(m_dot, &QAbstractButton::toggled, this, &CatAndMouseEffectConfig::updateDot);
    connect(m_dotSize, &QAbstractSlider::valueChanged, this, &CatAndMouseEffectConfig::updateDot);
    connect(m_dotColor, &ColorPill::colorChanged, this, &CatAndMouseEffectConfig::updateDot);
    page->addStretch();
}

void CatAndMouseEffectConfig::addStyles(QBoxLayout *card)
{
    m_style = bound(u"Style"_s, new Choice);
    m_style->setAccessibleName(u"畫風"_s);
    auto *tiles = new QHBoxLayout(m_style);
    tiles->setContentsMargins({});
    tiles->setSpacing(8);
    for (const QString &name : {u"貼紙"_s, u"插畫"_s, u"無白點"_s, u"無鼻子"_s}) {   // order as in catandmouse.kcfg
        m_styles.append(new Tile(name, 50));
        m_style->add(m_styles.last());
        tiles->addWidget(m_styles.last(), 1);
    }
    connect(m_style, &Choice::valueChanged, this, &CatAndMouseEffectConfig::updateLook);
    card->addWidget(m_style);
}

void CatAndMouseEffectConfig::addCoats(QBoxLayout *card)
{
    m_coat = bound(u"Palette"_s, new Choice);
    m_coat->setAccessibleName(u"毛色"_s);
    auto *tiles = new QGridLayout(m_coat);
    for (const QString &name : {u"三花"_s, u"黑貓"_s, u"橘貓"_s, u"灰貓"_s, u"暹羅貓"_s, u"白貓"_s, u"自訂"_s}) {   // order as in catandmouse.kcfg
        auto *tile = new Tile(name, 60);
        m_coat->add(tile);
        tiles->addWidget(tile, m_coats.size() / 4, m_coats.size() % 4);
        m_coats.append(tile);
    }
    connect(m_coat, &Choice::valueChanged, this, &CatAndMouseEffectConfig::updateLook);

    // The colours of a custom coat take the free eighth place next to its tile, so nothing has to move for them. They
    // lie on top of the Choice and not inside, because KConfigDialogManager does not look for more settings in there.
    auto *colors = new QWidget;
    auto *pills = new QVBoxLayout(colors);
    pills->setContentsMargins({});
    pills->setSpacing(6);
    for (const auto &[pill, entry, name] : {std::tuple(&m_fur, u"FurColor"_s, u"毛色"_s), std::tuple(&m_patch, u"PatchColor"_s, u"花紋"_s),
                                            std::tuple(&m_eyes, u"EyeColor"_s, u"眼睛"_s)}) {
        *pill = bound(entry, new ColorPill(name));
        pills->addWidget(*pill);
        connect(*pill, &ColorPill::colorChanged, this, &CatAndMouseEffectConfig::updateLook);
    }
    const auto showColors = [this, colors] { colors->setVisible(m_coat->value() == int(Cat::Coat::Custom)); };
    showColors();
    connect(m_coat, &Choice::valueChanged, colors, showColors);

    auto *layers = new QGridLayout;
    for (QGridLayout *grid : {tiles, layers}) {
        grid->setContentsMargins({});
        grid->setSpacing(8);
        for (int i = 0; i < 4; ++i) {
            grid->setColumnMinimumWidth(i, 104);   // of both grids, so that they stay in line
            grid->setColumnStretch(i, 1);
        }
        for (int i = 0; i < 2; ++i)
            grid->setRowStretch(i, 1);
    }
    layers->addWidget(m_coat, 0, 0, 2, 4);
    layers->addWidget(colors, 1, 3);
    card->addLayout(layers);
}

SwitchRow *CatAndMouseEffectConfig::addSwitch(QBoxLayout *card, const QString &entry, const QString &title, const QString &note, Pose pose)
{
    auto *row = bound(entry, new SwitchRow(title, note));
    m_faces.append({pose, &row->face});
    card->addWidget(row);
    return row;
}

void CatAndMouseEffectConfig::addReactions(QVBoxLayout *page)
{
    QBoxLayout *card = addCard(page, 8);
    for (const auto &[entry, title, note, pose] : {
             std::tuple(u"ReactClicks"_s, u"點擊與拖曳"_s, u"按一下就揮掌，按住就抓著一起走"_s, Pose::SwatLeft),
             std::tuple(u"ReactScroll"_s, u"捲動"_s, u"朝捲動的方向打滾"_s, Pose::Roll),
             std::tuple(u"ReactShake"_s, u"用力甩動"_s, u"甩得太大力，貓咪會頭暈跌倒"_s, Pose::SpinFall),
             std::tuple(u"ReactPurr"_s, u"輕輕撫摸"_s, u"慢慢來回移動，貓咪會呼嚕"_s, Pose::Purr),
             std::tuple(u"ReactVolume"_s, u"調整音量"_s, u"冒出 MEOW 對話框。Plasma 的音量提示要開著才有作用"_s, Pose::Meow),
             std::tuple(u"ReactBusy"_s, u"等待程式"_s, u"程式忙碌時，坐著陪你等"_s, Pose::Load),
         }) {
        // Switching a reaction on also shows it on the stage.
        connect(addSwitch(card, entry, title, note, pose), &QAbstractButton::clicked, m_stage, [this, pose](bool on) {
            if (on)
                m_stage->play(pose);
        });
    }
    auto *seconds = bound(u"SleepAfter"_s, new Stepper(u"多久後睡著"_s));
    seconds->setSuffix(u" 秒"_s);
    seconds->setSingleStep(5);
    seconds->setSpecialValueText(u"不睡覺"_s);   // shown for 0
    auto *sleep = new Row(u"睡覺"_s, u"停著不動這麼久，就會睡著"_s, seconds);
    m_faces.append({Pose::Sleep, &sleep->face});
    card->addWidget(sleep);   // the rows share the whole height of the page
}

void CatAndMouseEffectConfig::addCompatibility(QVBoxLayout *page)
{
    QBoxLayout *card = addCard(page, 8);
    addSwitch(card, u"PauseInFullscreen"_s, u"全螢幕時休息"_s, u"看影片、玩遊戲時，換回一般游標"_s, Pose::Sleep);
    addSwitch(card, u"PauseShakeCursor"_s, u"暫停「甩動游標」效果"_s, u"免得用力甩動時，KWin 又放大一般游標"_s, Pose::SpinFall);
    page->addStretch();
}

void CatAndMouseEffectConfig::updateLook()
{
    const auto coat = Cat::Coat(m_coat->value());
    const auto paletteOf = [this](Cat::Coat coat, Cat::Style style) {
        Cat::Palette palette = Cat::builtinPalette(coat, style);
        if (coat == Cat::Coat::Custom) {
            palette.fur = m_fur->color().rgb();
            palette.patch = m_patch->color().rgb();
            palette.eye = m_eyes->color().rgb();
        }
        return palette;
    };
    const auto wear = [](Picture &picture, Pose pose, const Cat::Palette &palette, int size) {
        picture.set([=](qreal ratio) { return portrait(pose, palette, size, ratio); });
    };
    const auto style = Cat::Style(m_style->value());
    const Cat::Palette chosen = paletteOf(coat, style);
    for (int i = 0; i < m_styles.size(); ++i)
        m_styles[i]->picture.set([look = paletteOf(coat, Cat::Style(i)), size = m_styles[i]->pictureSize](qreal ratio) { return closeUp(look, size, ratio); });
    for (int i = 0; i < m_coats.size(); ++i)
        wear(m_coats[i]->picture, Pose::Idle, paletteOf(Cat::Coat(i), style), m_coats[i]->pictureSize);
    for (const auto &[pose, face] : m_faces)
        wear(face->picture, pose, chosen, RowFace::PictureSize);
    m_stage->setLook(chosen);
    widget()->update();
}

void CatAndMouseEffectConfig::updateDot()
{
    const bool shown = m_dot->isChecked();
    const int size = m_dotSize->value();
    const QColor color = m_dotColor->color();
    m_dotSize->parentWidget()->setEnabled(shown);   // with the name, the value and the colour
    m_dot->face.picture.set([=](qreal ratio) { return artist().renderDot(qRound(size * ratio) | 1, color); });
    m_dot->update();
    m_stage->setDot(shown ? size : 0, color);
}

void CatAndMouseEffectConfig::load()
{
    KWin::CatAndMouseConfig::self()->load();   // the file may have changed since System Settings read it first
    KCModule::load();
}

void CatAndMouseEffectConfig::save()
{
    KCModule::save();
    // Sent without waiting for an answer: a busy KWin must not freeze this window.
    auto message = QDBusMessage::createMethodCall(u"org.kde.KWin"_s, u"/Effects"_s, u"org.kde.kwin.Effects"_s, u"reconfigureEffect"_s);
    message << u"catandmouse"_s;
    QDBusConnection::sessionBus().send(message);
}

K_PLUGIN_CLASS(CatAndMouseEffectConfig)

#include "catandmouse_config.moc"
