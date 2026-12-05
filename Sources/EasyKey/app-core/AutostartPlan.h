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

// What registering autostart means. Autostart is always the unelevated
// HKCU Run value. The elevated logon task is never registered again:
// it would launch the exe path - which any process running as the user
// can rename and replace - with highest privileges at logon, with no
// trusted code running first to verify it. Any task an older version
// registered is deleted, so the first run of a fixed build closes the
// hole on machines that already have it.
struct AutostartPlan {
    bool runValue;
    bool deleteAdminTask;
};

inline AutostartPlan autostartPlan(bool runWithWindows) {
    return {runWithWindows, true};
}
