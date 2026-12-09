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

    //expand-all / collapse-all: from a partial mask, expand sets every
    //bit and collapse clears them all
    const int partialMask = (1 << SETTINGS_GROUP_TYPING) | (1 << SETTINGS_GROUP_SYSTEM);
    check(settingsGroupExpandAllMask() == 0xFE, "expand-all: mask is every group bit");
    check(settingsGroupCollapseAllMask() == 0, "collapse-all: mask is empty");
    check(settingsGroupExpandAllEnabled(partialMask), "expand-all: enabled at a partial mask");
    check(settingsGroupCollapseAllEnabled(partialMask), "collapse-all: enabled at a partial mask");

    //at the full mask Expand is disabled and Collapse enabled; at the
    //empty mask the inverse - the links' disabled state IS the state
    check(!settingsGroupExpandAllEnabled(0xFE), "expand-all: disabled at the full mask");
    check(settingsGroupCollapseAllEnabled(0xFE), "collapse-all: enabled at the full mask");
    check(settingsGroupExpandAllEnabled(0), "expand-all: enabled at the empty mask");
    check(!settingsGroupCollapseAllEnabled(0), "collapse-all: disabled at the empty mask");

    //the predicates read the sanitized mask: stray bits outside the
    //group range do not fake a partial state
    check(!settingsGroupExpandAllEnabled(-1), "expand-all: disabled at a junk full mask");
    check(!settingsGroupCollapseAllEnabled(1), "collapse-all: disabled at a junk empty mask");

    //negative: toggling one group after expand-all keeps the other six
    //open and re-enables Expand
    const int afterOneToggle = settingsGroupToggle(settingsGroupExpandAllMask(), SETTINGS_GROUP_TYPING);
    check(afterOneToggle == 0xFC, "expand-all then toggle: only the toggled bit clears");
    check(!settingsGroupIsOpen(afterOneToggle, SETTINGS_GROUP_TYPING), "expand-all then toggle: toggled group closed");
    bool othersStayOpen = true;
    for (int g = SETTINGS_GROUP_APPEARANCE; g <= SETTINGS_GROUP_SYSTEM; g++)
        othersStayOpen = othersStayOpen && settingsGroupIsOpen(afterOneToggle, g);
    check(othersStayOpen, "expand-all then toggle: the other six stay open");
    check(settingsGroupExpandAllEnabled(afterOneToggle), "expand-all then toggle: Expand re-enabled");
    check(settingsGroupCollapseAllEnabled(afterOneToggle), "expand-all then toggle: Collapse still enabled");

    //the Advanced container transitions: closed -> open expands every
    //group (whatever the latent mask was), open -> closed clears all
    check(settingsGroupAdvancedToggle(0, false).mask == 0xFE && settingsGroupAdvancedToggle(0, false).advancedOpen,
          "advanced: closed opens with all bits set");
    check(settingsGroupAdvancedToggle(0x02, false).mask == 0xFE && settingsGroupAdvancedToggle(0x02, false).advancedOpen,
          "advanced: closed with a latent partial mask still expands all");
    check(settingsGroupAdvancedToggle(0xFE, true).mask == 0 && !settingsGroupAdvancedToggle(0xFE, true).advancedOpen,
          "advanced: open full closes and clears");
    check(settingsGroupAdvancedToggle(0xFC, true).mask == 0 && !settingsGroupAdvancedToggle(0xFC, true).advancedOpen,
          "advanced: open partial closes and clears");

    //migration default: any stored group open -> container open; zero
    //or junk-only masks -> closed
    check(settingsGroupAdvancedOpenDefault(0x02), "advanced migration: one group open starts open");
    check(settingsGroupAdvancedOpenDefault(0xFE), "advanced migration: full mask starts open");
    check(settingsGroupAdvancedOpenDefault(-1), "advanced migration: junk full mask starts open");
    check(!settingsGroupAdvancedOpenDefault(0), "advanced migration: zero mask starts closed");
    check(!settingsGroupAdvancedOpenDefault(1), "advanced migration: junk-only mask starts closed");

    //negative: an individual group toggle while the container is open
    //changes only the mask - the container flag is untouched, and the
    //next Advanced click from that partial state still closes all
    {
        SettingsGroupAdvancedState state { settingsGroupExpandAllMask(), true };
        state.mask = settingsGroupToggle(state.mask, SETTINGS_GROUP_TYPING);
        check(state.mask == 0xFC && state.advancedOpen,
              "advanced negative: group toggle while open keeps the container open");
        SettingsGroupAdvancedState closed = settingsGroupAdvancedToggle(state.mask, state.advancedOpen);
        check(closed.mask == 0 && !closed.advancedOpen,
              "advanced negative: next Advanced click closes everything");
    }

    //the Advanced button placement on the Input method label row:
    //right-aligned (text bounds end at the content right edge), and
    //NOT a full-width row - its span is the text width only, leaving
    //the label side of the row to the label
    check(settingsAdvancedButtonLeft(426, 62) == 364,
          "advanced button: left edge places text at the right edge");
    check(settingsAdvancedButtonLeft(426, 62) + 62 == 426,
          "advanced button: right-aligned at the content edge");
    check(settingsAdvancedButtonLeft(426, 62) > 426 / 2,
          "advanced button negative: span is text-width, not a full-width row");
    check(settingsAdvancedButtonLeft(426, 30) > settingsAdvancedButtonLeft(426, 62),
          "advanced button: narrower text sits further right");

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
