//
//  SettingsGroupStateTests.cpp
//  EasyKey
//  Copyright (C) 2026 Cino
//  SPDX-License-Identifier: GPL-3.0-only
//
//  Unit 4 (R7a): the Settings open-group bitmask - first-run default,
//  sanitize on load, multi-open toggling, and the save/restore round
//  trip the registry value vSettingsGroupOpen relies on.
//

#include <cstdio>

#include "SettingsGroupState.h"

static int failures = 0;
static int total = 0;
static void check(bool cond, const char* label) {
    ++total;
    if (!cond) {
        ++failures;
        std::printf("FAIL [%s]\n", label);
    }
}

int main() {
    //first run: Typing open, everything else closed
    const int first = settingsGroupDefaultOpen();
    check(settingsGroupIsOpen(first, SETTINGS_GROUP_TYPING), "default: Typing open");
    check(!settingsGroupIsOpen(first, SETTINGS_GROUP_APPEARANCE), "default: Appearance closed");
    check(!settingsGroupIsOpen(first, SETTINGS_GROUP_SYSTEM), "default: System closed");
    check(first == settingsGroupSanitize(first), "default: already sanitized");

    //sanitize drops bit 0 and bits past the last group, keeps 1..7
    check(settingsGroupSanitize(0xFF) == 0xFE, "sanitize: 0xFF -> 0xFE");
    check(settingsGroupSanitize(0) == 0, "sanitize: 0 stays 0");
    check(settingsGroupSanitize(-1) == 0xFE, "sanitize: -1 -> valid bits only");
    check(settingsGroupSanitize(1 << 3) == 1 << 3, "sanitize: a real bit survives");

    //multi-open: opening a second group keeps the first one open
    int mask = settingsGroupToggle(0, SETTINGS_GROUP_TYPING);
    mask = settingsGroupToggle(mask, SETTINGS_GROUP_SYSTEM);
    check(settingsGroupIsOpen(mask, SETTINGS_GROUP_TYPING), "multi-open: Typing still open");
    check(settingsGroupIsOpen(mask, SETTINGS_GROUP_SYSTEM), "multi-open: System open too");
    check(!settingsGroupIsOpen(mask, SETTINGS_GROUP_SPELLING), "multi-open: Spelling untouched");

    //closing one group leaves the others alone
    mask = settingsGroupToggle(mask, SETTINGS_GROUP_TYPING);
    check(!settingsGroupIsOpen(mask, SETTINGS_GROUP_TYPING), "toggle off: Typing closed");
    check(settingsGroupIsOpen(mask, SETTINGS_GROUP_SYSTEM), "toggle off: System stays open");

    //out-of-range ids never change the mask
    check(settingsGroupToggle(mask, 0) == mask, "toggle: id 0 is a no-op");
    check(settingsGroupToggle(mask, 8) == mask, "toggle: id 8 is a no-op");

    //save/restore round trip over every storable mask: what the
    //registry write keeps is exactly what the load reads back
    for (int stored = 0; stored <= 0xFE; stored += 2) {
        const int restored = settingsGroupSanitize(stored);
        if (restored != stored) {
            check(false, "round trip: a valid mask restores unchanged");
            break;
        }
        if (stored == 0xFE)
            check(true, "round trip: a valid mask restores unchanged");
    }

    std::printf("SettingsGroupStateTests: %d/%d passed\n", total - failures, total);
    return failures == 0 ? 0 : 1;
}
