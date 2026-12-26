// SPDX-FileCopyrightText: 2026 Cat and Mouse contributors
// SPDX-License-Identifier: GPL-2.0-or-later
#include "crashguard.h"
#include <QDir>
#include <QFile>
#include <QFileInfo>
#include <QStandardPaths>
#include <chrono>

using namespace std::chrono_literals;

namespace KWin
{
static constexpr auto SettleTime = 60s;
static constexpr int MaxCrashes = 2;

CrashGuard::CrashGuard()
{
    QFile file(path());
    QDir().mkpath(QFileInfo(file).path());
    if (file.open(QIODevice::WriteOnly | QIODevice::Append)) {
        file.putChar('x');
    }
    m_settled.setSingleShot(true);
    m_settled.callOnTimeout([] { QFile::remove(path()); });
    m_settled.start(SettleTime);
}

CrashGuard::~CrashGuard()
{
    QFile::remove(path());
}

bool CrashGuard::tripped()
{
    return QFileInfo(path()).size() >= MaxCrashes;
}

QString CrashGuard::path()
{
    return QStandardPaths::writableLocation(QStandardPaths::GenericStateLocation) + QStringLiteral("/catandmouse-crashes");
}
}
