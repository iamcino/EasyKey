/*----------------------------------------------------------
EasyKey - Vietnamese input for Windows 11.
Copyright (C) 2026 Cino

SPDX-License-Identifier: GPL-3.0-only

Which key events hold-and-reinject may hold (app-core/HeldKeyAdmit.h).
Production admits physical keys only (design debate/claude-omnibox5-design.md
section 2). The live rig types with SendInput, so all its keys are injected;
a test-only registry switch, default OFF, lets the hook also admit injected
keys stamped with the rig marker, and only those:
 1. flag OFF: injected keys are never admitted, whatever they carry;
 2. flag ON + rig marker: admitted;
 3. flag ON + another marker, or none: not admitted;
 4. physical keys are admitted either way;
 5. the registry value turns the switch ON only when it is exactly 1;
 6. the rig marker differs from EasyKey's own tags.
-----------------------------------------------------------*/
#include <cstdio>
#include "../app-core/HeldKeyAdmit.h"

static int total = 0, failures = 0;
static void check(bool ok, const char* label) {
    ++total;
    if (!ok) {
        ++failures;
        std::printf("FAIL [%s]\n", label);
    }
}

//EasyKey's own dwExtraInfo tags (win32 EasyKey.cpp)
static const uint64_t OWN = 0x4F4B4559, REPLAY_ENGINE = 0x4F4B5245, REPLAY_RAW = 0x4F4B5257;
static const uint64_t RIG = EASYKEY_RIG_MARKER;

static void testFlagOff() {
    check(!heldKeyAdmissible(true, 0, false), "1: OFF: injected, no marker: not admitted");
    check(!heldKeyAdmissible(true, RIG, false), "1: OFF: injected with the rig marker: not admitted");
    check(!heldKeyAdmissible(true, 0x12345678, false), "1: OFF: injected, another tool's marker: not admitted");
    check(!heldKeyAdmissible(true, REPLAY_ENGINE, false), "1: OFF: an engine replay: not admitted");
    check(!heldKeyAdmissible(true, REPLAY_RAW, false), "1: OFF: a raw replay: not admitted");
}

static void testFlagOnRigMarker() {
    check(heldKeyAdmissible(true, RIG, true), "2: ON: injected with the rig marker: admitted");
}

static void testFlagOnOtherMarker() {
    check(!heldKeyAdmissible(true, 0, true), "3: ON: injected, no marker: not admitted");
    check(!heldKeyAdmissible(true, 0x12345678, true), "3: ON: injected, another tool's marker: not admitted");
    check(!heldKeyAdmissible(true, RIG + 1, true), "3: ON: injected, a marker one off the rig's: not admitted");
    check(!heldKeyAdmissible(true, RIG | (uint64_t(1) << 32), true), "3: ON: the rig marker in the low 32 bits only: not admitted");
    check(!heldKeyAdmissible(true, OWN, true), "3: ON: EasyKey's own tag: not admitted");
    check(!heldKeyAdmissible(true, REPLAY_ENGINE, true), "3: ON: an engine replay is never held again");
    check(!heldKeyAdmissible(true, REPLAY_RAW, true), "3: ON: a raw replay is never held again");
}

static void testPhysical() {
    check(heldKeyAdmissible(false, 0, false), "4: OFF: a physical key is admitted");
    check(heldKeyAdmissible(false, 0, true), "4: ON: a physical key is admitted");
    check(heldKeyAdmissible(false, 0x12345678, false), "4: OFF: a physical key a filter driver tagged is admitted (as today)");
    check(heldKeyAdmissible(false, RIG, false), "4: OFF: a physical key is admitted whatever it carries");
}

static void testRegValue() {
    check(!rigAdmitSwitchFromRegValue(0), "5: registry 0: OFF");
    check(rigAdmitSwitchFromRegValue(1), "5: registry 1: ON");
    check(!rigAdmitSwitchFromRegValue(2), "5: registry 2: OFF (only exactly 1 turns it on)");
    check(!rigAdmitSwitchFromRegValue(-1), "5: registry -1: OFF");
}

static void testMarkerDistinct() {
    check(RIG != OWN, "6: rig marker != EASYKEY_EXTRA_INFO");
    check(RIG != REPLAY_ENGINE, "6: rig marker != EASYKEY_REPLAY_ENGINE");
    check(RIG != REPLAY_RAW, "6: rig marker != EASYKEY_REPLAY_RAW");
    check(RIG != 0, "6: rig marker != 0 (what other tools usually send)");
}

int main() {
    testFlagOff();
    testFlagOnRigMarker();
    testFlagOnOtherMarker();
    testPhysical();
    testRegValue();
    testMarkerDistinct();
    std::printf("HeldKeyAdmitTests: %d/%d passed\n", total - failures, total);
    return failures ? 1 : 0;
}
