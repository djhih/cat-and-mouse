// SPDX-FileCopyrightText: 2026 Cat and Mouse contributors
// SPDX-License-Identifier: GPL-2.0-or-later
// The settings page as a plugin: it is found under the name that the effect gives, has a control for every setting, and
// what is changed there arrives in the file that the effect reads. Works on a private configuration folder.
#include <KCModule>
#include <KConfig>
#include <KConfigGroup>
#include <KPluginFactory>
#include <KPluginMetaData>
#include <QAbstractButton>
#include <QColor>
#include <QJsonDocument>
#include <QJsonObject>
#include <QMetaProperty>
#include <QTemporaryDir>
#include <QTest>
#include <QXmlStreamReader>

using namespace Qt::StringLiterals;

struct Entry { QString name, type, usual; QVariant value; QStringList choices; };   // value: one that is not the default

static QList<Entry> entries()
{
    QFile file(QStringLiteral(SETTINGS));
    if (!file.open(QIODevice::ReadOnly))
        return {};
    QList<Entry> all;
    for (QXmlStreamReader xml(&file); !xml.atEnd();) {
        xml.readNext();
        if (!xml.isStartElement())
            continue;
        if (xml.name() == "entry"_L1) {
            all << Entry{xml.attributes().value("name"_L1).toString(), xml.attributes().value("type"_L1).toString(), {}, {}, {}};
        } else if (xml.name() == "choice"_L1) {
            all.last().choices << xml.attributes().value("name"_L1).toString();
        } else if (xml.name() == "default"_L1) {
            Entry &entry = all.last();
            const QString text = entry.usual = xml.readElementText();
            entry.value = entry.type == "Bool"_L1 ? QVariant(text != "true"_L1) : entry.type == "Int"_L1 ? QVariant(text.toInt() + 7)
                : entry.type == "Enum"_L1 ? QVariant(entry.choices.indexOf(text) ? 0 : 1) : QVariant(QColor(1, 2, 3));
        }
    }
    return all;
}

class SettingsTest : public QObject
{
    Q_OBJECT
    QTemporaryDir m_home;

    // In a window, as in System Settings. It owns what KCModule::widget() creates; without one nobody would.
    struct Page {
        std::unique_ptr<QWidget> window = std::make_unique<QWidget>();
        KCModule *module = nullptr;
        KCModule *operator->() const { return module; }
    };
    static Page page()
    {
        Page page;
        const auto loaded = KPluginFactory::instantiatePlugin<KCModule>(KPluginMetaData(u"kwin/effects/configs/kwin_catandmouse_config"_s), page.window.get());
        if (!loaded)
            qWarning() << loaded.errorString;
        else
            loaded.plugin->load();
        page.module = loaded.plugin;
        return page;
    }
    static QMetaProperty valueOf(const QWidget *control) { return control->metaObject()->userProperty(); }

private Q_SLOTS:
    void initTestCase()
    {
        qputenv("XDG_CONFIG_HOME", QFile::encodeName(m_home.path()));
        QCoreApplication::setLibraryPaths({QStringLiteral(PLUGINS)});
    }

    void effectNamesThisPage()
    {
        const KPluginMetaData effect(u"kwin/effects/plugins/catandmouse"_s);
        QVERIFY(effect.isValid());
        QCOMPARE(effect.pluginId(), u"catandmouse"_s);
        QVERIFY(KPluginMetaData(u"kwin/effects/configs/"_s + effect.value(u"X-KDE-ConfigModule"_s), KPluginMetaData::AllowEmptyMetaData).isValid());
    }

    void everySettingHasAControlThatWorks()
    {
        const QList<Entry> all = entries();
        QVERIFY(all.size() > 15);
        const auto module = page();
        QVERIFY(module.module);
        for (const Entry &entry : all) {
            auto *control = module->widget()->findChild<QWidget *>("kcfg_"_L1 + entry.name);
            QVERIFY2(control, qPrintable(entry.name));
            QVERIFY(!module->needsSave());
            QVERIFY(valueOf(control).write(control, entry.value));
            QVERIFY2(module->needsSave(), qPrintable(entry.name));
            module->save();

            const KConfig file(m_home.filePath(u"kwinrc"_s), KConfig::SimpleConfig);
            const KConfigGroup saved = file.group(u"Effect-catandmouse"_s);
            QVERIFY2(saved.hasKey(entry.name), qPrintable(entry.name));
            if (entry.type == "Color"_L1)
                QCOMPARE(saved.readEntry(entry.name, QColor()), entry.value.value<QColor>());
            else if (entry.type == "Bool"_L1)
                QCOMPARE(saved.readEntry(entry.name, !entry.value.toBool()), entry.value.toBool());
            else if (entry.type == "Int"_L1)
                QCOMPARE(saved.readEntry(entry.name, -1), entry.value.toInt());
        }
        const auto again = page();   // and it shows what was saved
        for (const Entry &entry : all) {
            const auto *control = again->widget()->findChild<QWidget *>("kcfg_"_L1 + entry.name);
            QCOMPARE(valueOf(control).read(control), entry.value);
        }
        again->defaults();
        again->save();
        const KConfig file(m_home.filePath(u"kwinrc"_s), KConfig::SimpleConfig);
        const KConfigGroup saved = file.group(u"Effect-catandmouse"_s);
        QCOMPARE(saved.keyList(), QStringList());
    }

    // Each choice has a button of its own at the right place, or else saving would replace it by another one.
    void everyChoiceIsKept()
    {
        int tried = 0;
        for (const Entry &entry : entries()) {
            for (int i = 0; i < entry.choices.size(); ++i, ++tried) {
                {
                    KConfig file(m_home.filePath(u"kwinrc"_s), KConfig::SimpleConfig);
                    file.group(u"Effect-catandmouse"_s).writeEntry(entry.name, entry.choices[i]);
                }
                const auto module = page();
                QVERIFY(module.module);
                auto *control = module->widget()->findChild<QWidget *>("kcfg_"_L1 + entry.name);
                QCOMPARE(valueOf(control).read(control).toInt(), i);
                QCOMPARE(control->findChildren<QAbstractButton *>().size(), entry.choices.size());
                valueOf(control).write(control, i ? 0 : 1);   // away and back again
                module->save();
                valueOf(control).write(control, i);
                module->save();
                const KConfig file(m_home.filePath(u"kwinrc"_s), KConfig::SimpleConfig);
                const KConfigGroup saved = file.group(u"Effect-catandmouse"_s);
                QCOMPARE(saved.readEntry(entry.name, entry.usual), entry.choices[i]);   // the default is not written down
            }
            KConfig(m_home.filePath(u"kwinrc"_s), KConfig::SimpleConfig).deleteGroup(u"Effect-catandmouse"_s);
        }
        QCOMPARE(tried, 4 + 7);
    }

    void previewShowsWhatIsChosen()
    {
        const auto module = page();
        module->widget()->resize(module->widget()->sizeHint());
        const auto preview = [&] { return module->widget()->grab({0, 0, 400, 460}).toImage(); };
        const auto set = [&](const QString &entry, const QVariant &value) {
            auto *control = module->widget()->findChild<QWidget *>("kcfg_"_L1 + entry);
            return valueOf(control).write(control, value);
        };
        QImage before = preview();
        for (const auto &[entry, value] : std::initializer_list<std::pair<QString, QVariant>>{
                 {u"Style"_s, 1}, {u"Palette"_s, 2}, {u"Size"_s, 120}, {u"DotSize"_s, 30}, {u"DotColor"_s, QColor(200, 40, 40)}, {u"ShowDot"_s, false}}) {
            QVERIFY(set(entry, value));
            const QImage after = preview();
            QVERIFY2(after != before, qPrintable(entry));
            before = after;
        }
    }

    void survivesNonsense()
    {
        {
            KConfig file(m_home.filePath(u"kwinrc"_s), KConfig::SimpleConfig);
            KConfigGroup group = file.group(u"Effect-catandmouse"_s);
            for (const Entry &entry : entries())
                group.writeEntry(entry.name, entry.type == "Int"_L1 ? u"99999999999"_s : u"nonsense"_s);
        }
        const auto module = page();
        QVERIFY(module.module);
        module->widget()->resize(900, 600);
        QVERIFY(!module->widget()->grab().isNull());
    }
};

QTEST_MAIN(SettingsTest)
#include "settings_test.moc"
