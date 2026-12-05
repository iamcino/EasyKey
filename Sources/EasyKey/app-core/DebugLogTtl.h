/*----------------------------------------------------------
EasyKey - Vietnamese input for Windows 11.
Copyright (C) 2026 Cino

SPDX-License-Identifier: GPL-3.0-only OR MIT

This file was written for EasyKey and holds no OpenKey code.
Inside EasyKey it is used under the GNU GPL version 3, like
the rest of the program. On its own you may also use it under
the MIT license, see LICENSES/MIT.txt.
-----------------------------------------------------------*/
#pragma once

#include <cstdint>

// The diagnostic key log records every key event, so it stops on its own:
// 30 minutes after it opened, logging ends, the registry switch goes back
// to 0, and turning it on again is a deliberate act. Without the limit, a
// forgotten switch keeps recording password fields indefinitely.
constexpr uint64_t kDebugLogTtlMs = 30ull * 60 * 1000;

inline bool debugLogTtlExpired(uint64_t openedAtMs, uint64_t nowMs) {
    return nowMs >= openedAtMs && nowMs - openedAtMs >= kDebugLogTtlMs;
}
