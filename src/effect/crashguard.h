// SPDX-FileCopyrightText: 2026 Cat and Mouse contributors
// SPDX-License-Identifier: GPL-2.0-or-later
#pragma once
#include <QString>
#include <QTimer>

namespace KWin
{
// Keeps a bug in this effect from trapping the user in a crash loop: KWin restarts after a crash and loads the same
// effects again. A small file holds one byte for every load that KWin has not outlived yet. An orderly unload, or
// SettleTime without a crash, removes it.
class CrashGuard
{
public:
    CrashGuard();
    ~CrashGuard();
    static bool tripped();
    static QString path();

private:
    QTimer m_settled;
};
}
