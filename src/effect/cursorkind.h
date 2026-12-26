// SPDX-FileCopyrightText: 2026 Cat and Mouse contributors
// SPDX-License-Identifier: GPL-2.0-or-later
#pragma once
#include "utils/cursortheme.h"
#include <QImage>
#include <QList>

namespace KWin
{
class CursorSource;

// What the program under the pointer wants the pointer to say.
enum class CursorKind { Blank, Arrow, Busy, Special };

class CursorClassifier
{
public:
    struct Known {
        CursorKind kind;
        QImage thumbnail;
    };
    CursorKind classify(const CursorSource *source);

private:
    CursorTheme m_theme;
    QList<Known> m_known;   // images of m_theme
};
}
