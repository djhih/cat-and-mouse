// SPDX-FileCopyrightText: 2026 Cat and Mouse contributors
// SPDX-License-Identifier: GPL-2.0-or-later
#pragma once
// wayland/surface.h of KWin pulls in this Vulkan header for a single type, in a struct that this effect never touches.
// Declaring the type here saves everyone who builds the effect from installing vulkan-headers.
enum VkFormat : int;
