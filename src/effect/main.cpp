// SPDX-FileCopyrightText: 2026 Cat and Mouse contributors
// SPDX-License-Identifier: GPL-2.0-or-later
#include "catandmouse.h"

namespace KWin
{
KWIN_EFFECT_FACTORY_SUPPORTED(CatAndMouseEffect, "metadata.json", return CatAndMouseEffect::supported();)
}

#include "main.moc"
