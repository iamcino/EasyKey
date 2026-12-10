//
//  SettingsGroupStateTests.cpp
//  EasyKey
//  Copyright (C) 2026 Cino
//  SPDX-License-Identifier: GPL-3.0-only
//
//  The Settings Advanced expander state, restored to the original
//  1.2.7 semantics (owner ruling 2026-12-10): session-only mask,
//  accordion groups, close resets the mask to 0. These tests replace
//  the 1.3.x cases that pinned persistence, multi-open toggling,
//  expand-all and the label-row button - each replaced case is named
//  in the restore PR body.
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
    //session start (every launch, and a fresh window): the mask is 0
    //and the expander starts closed - nothing is restored from a
    //previous launch, so Settings always opens compact
    const int start = settingsGroupSessionMask();
    check(start == 0, "session: mask starts at 0");
    check(!settingsGroupIsOpen(start, SETTINGS_GROUP_TYPING), "session: Typing closed at start");
    check(!settingsGroupIsOpen(start, SETTINGS_GROUP_SYSTEM), "session: System closed at start");

    //sanitize drops bit 0 and bits past the last group, keeps 1..7
    check(settingsGroupSanitize(0xFF) == 0xFE, "sanitize: 0xFF -> 0xFE");
    check(settingsGroupSanitize(0) == 0, "sanitize: 0 stays 0");
    check(settingsGroupSanitize(-1) == 0xFE, "sanitize: -1 -> valid bits only");
    check(settingsGroupSanitize(1 << 3) == 1 << 3, "sanitize: a real bit survives");

    //opening the expander from a fresh session shows every group
    //closed: open -> mask 0
    {
        SettingsExpanderState s = settingsExpanderToggle(settingsGroupSessionMask(), false);
        check(s.expanded, "expander: opens");
        check(s.mask == 0, "expander: open shows mask 0");
    }

    //accordion: opening one group opens only that group
    int mask = settingsGroupToggleAccordion(0, SETTINGS_GROUP_TYPING);
    check(mask == (1 << SETTINGS_GROUP_TYPING), "accordion: only Typing open");
    check(settingsGroupIsOpen(mask, SETTINGS_GROUP_TYPING), "accordion: Typing open");
    check(!settingsGroupIsOpen(mask, SETTINGS_GROUP_SYSTEM), "accordion: System closed");

    //opening a second group closes the first - never two open at once
    mask = settingsGroupToggleAccordion(mask, SETTINGS_GROUP_SYSTEM);
    check(mask == (1 << SETTINGS_GROUP_SYSTEM), "accordion: only System open");
    check(!settingsGroupIsOpen(mask, SETTINGS_GROUP_TYPING), "accordion: Typing closed by System");
    check(settingsGroupIsOpen(mask, SETTINGS_GROUP_SYSTEM), "accordion: System open");

    //clicking the one open group closes it, back to mask 0
    mask = settingsGroupToggleAccordion(mask, SETTINGS_GROUP_SYSTEM);
    check(mask == 0, "accordion: clicking the open group closes it");

    //out-of-range ids never change the mask
    check(settingsGroupToggleAccordion(mask, 0) == mask, "accordion: id 0 is a no-op");
    check(settingsGroupToggleAccordion(mask, 8) == mask, "accordion: id 8 is a no-op");

    //closing the expander resets the mask to 0, whatever was open
    {
        SettingsExpanderState s = settingsExpanderToggle(1 << SETTINGS_GROUP_SYSTEM, true);
        check(!s.expanded, "expander: closes");
        check(s.mask == 0, "expander: close resets mask to 0");
    }

    //and reopening after a close therefore shows every group closed
    {
        SettingsExpanderState s = settingsExpanderToggle(1 << SETTINGS_GROUP_TYPING, true);
        s = settingsExpanderToggle(s.mask, s.expanded);
        check(s.expanded && s.mask == 0, "expander: reopen shows all groups closed");
    }

    //negative: no sequence of group toggles ever leaves two groups
    //open at once - the mask is always 0 or a single bit
    {
        int m = 0;
        bool ok = true;
        for (int g = SETTINGS_GROUP_TYPING; g <= SETTINGS_GROUP_SYSTEM; g++) {
            m = settingsGroupToggleAccordion(m, g);
            ok = ok && (m == 0 || m == (1 << g));
        }
        check(ok, "accordion negative: mask is always 0 or one bit");
    }

    //header hit band (field defect 1.3.0): the layout rect stops at the
    //card inset (SIDE=14 of a 440-wide client, so the old hit area ended
    //at x=426) and clicks in the strip beside the card - where a click
    //aimed at the chevron lands - never toggled the group. The band is
    //the full client width at the header row's vertical span.
    const int rowTop = 100, rowBottom = 138, clientWidth = 440;
    check(settingsGroupHeaderHit(430, 119, rowTop, rowBottom, clientWidth), "header hit: right strip beside the card (x=430) hits");
    check(settingsGroupHeaderHit(439, 119, rowTop, rowBottom, clientWidth), "header hit: last client pixel (x=439) hits");
    check(settingsGroupHeaderHit(426, 119, rowTop, rowBottom, clientWidth), "header hit: old inset edge (x=426) hits");
    check(settingsGroupHeaderHit(0, 119, rowTop, rowBottom, clientWidth), "header hit: left strip beside the card (x=0) hits");
    check(settingsGroupHeaderHit(200, 100, rowTop, rowBottom, clientWidth), "header hit: top edge row hits");
    check(settingsGroupHeaderHit(200, 137, rowTop, rowBottom, clientWidth), "header hit: bottom edge row hits");
    check(!settingsGroupHeaderHit(440, 119, rowTop, rowBottom, clientWidth), "header hit: x at client width misses");
    check(!settingsGroupHeaderHit(-1, 119, rowTop, rowBottom, clientWidth), "header hit: negative x misses");
    check(!settingsGroupHeaderHit(200, 99, rowTop, rowBottom, clientWidth), "header hit: one row above the header misses");
    check(!settingsGroupHeaderHit(200, 138, rowTop, rowBottom, clientWidth), "header hit: one row below the header misses");

    std::printf("SettingsGroupStateTests: %d/%d passed\n", total - failures, total);
    return failures == 0 ? 0 : 1;
}
