/*----------------------------------------------------------
EasyKey - Vietnamese input for Windows 11.
Copyright (C) 2026 Cino

SPDX-License-Identifier: GPL-3.0-only OR MIT

This file was written for EasyKey and holds no OpenKey code.
Inside EasyKey it is used under the GNU GPL version 3, like
the rest of the program. On its own you may also use it under
the MIT license, see LICENSES/MIT.txt.
-----------------------------------------------------------*/
#include "AutostartPlan.h"

#include <cstdio>

static int failures = 0;

static void check(bool condition, const char* name) {
    if (!condition) {
        std::printf("FAIL [%s]\n", name);
        failures++;
    }
}

int main() {
    // Autostart is always the unelevated Run value; the elevated logon
    // task is never registered again and any existing one is deleted,
    // whatever the RunAsAdmin setting says (S3-B: an elevated logon
    // task would run a user-writable exe path with highest privileges).
    AutostartPlan on = autostartPlan(true);
    check(on.runValue, "autostart on sets the Run value");
    check(on.deleteAdminTask, "autostart on deletes any admin task");

    AutostartPlan off = autostartPlan(false);
    check(!off.runValue, "autostart off clears the Run value");
    check(off.deleteAdminTask, "autostart off deletes any admin task");

    if (failures == 0)
        std::printf("AutostartPlanTests: all passed\n");
    return failures == 0 ? 0 : 1;
}
