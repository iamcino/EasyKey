/*----------------------------------------------------------
EasyKey - Vietnamese input for Windows 11.
Copyright (C) 2026 Cino

SPDX-License-Identifier: GPL-3.0-only

The four modifier and Escape sites consume the vk copied at hook entry
(app-core/EntryVkRead.h). A nested keyup overwrites the global keyboard
slot and does not restore it. That overwrite must not change what the
sites consume. The observed stale read on an engine replay of W was
0xE6F6A73; the entry vk was 0x57.
-----------------------------------------------------------*/
#include <cstdio>
#include <cstdint>
#include "../app-core/EntryVkRead.h"

static int total = 0, failures = 0;
static void check(bool ok, const char* label) {
    ++total;
    if (!ok) {
        ++failures;
        std::printf("FAIL [%s]\n", label);
    }
}

//The global the hook keeps. A nested call points it at another lParam, and
//after that call returns the old slot can read as leftover bytes.
struct LiveKbSlot {
    uint32_t vkCode;
};

static const uint32_t kW = 0x57;
static const uint32_t kStale = 0x0E6F6A73;
static const uint32_t kLShift = 0xA0;

static void overwrite(LiveKbSlot* live, uint32_t vk) {
    live->vkCode = vk;
}

static void testReplayW() {
    LiveKbSlot live;
    live.vkCode = kW;
    const uint32_t entry = live.vkCode;
    overwrite(&live, kStale);

    const EntryVkConsumption sites = consumeEntryVk(entry);
    check(sites.setModifierMask == kW, "SetModifierMask consumes entry 0x57, not the overwritten slot");
    check(!sites.keyDownEscape, "keydown Escape comparison consumes entry 0x57, not the overwritten slot");
    check(sites.unsetModifierMask == kW, "UnsetModifierMask consumes entry 0x57, not the overwritten slot");
    check(!sites.keyUpEscape, "keyup Escape comparison consumes entry 0x57, not the overwritten slot");
    check(live.vkCode == kStale, "the live slot still holds 0xE6F6A73");
    check(sites.setModifierMask != live.vkCode, "SetModifierMask does not consume the live slot");
    check(sites.unsetModifierMask != live.vkCode, "UnsetModifierMask does not consume the live slot");
    check((sites.setModifierMask & 0xFFFF) == kW, "the mask value keeps 0x57 in the low 16 bits");
    check((sites.setModifierMask & 0xFFFF) != 0x6A73, "the mask value is not the low 16 bits of 0xE6F6A73");
    check(sites.keyDownEscape == (entry == kEntryVkEscape), "keydown Escape follows the entry vk");
    check(sites.keyUpEscape == (entry == kEntryVkEscape), "keyup Escape follows the entry vk");
}

static void testEscapeEntry() {
    LiveKbSlot live;
    live.vkCode = kEntryVkEscape;
    const uint32_t entry = live.vkCode;
    overwrite(&live, kW);

    const EntryVkConsumption sites = consumeEntryVk(entry);
    check(sites.setModifierMask == kEntryVkEscape, "SetModifierMask consumes entry Escape after the slot becomes W");
    check(sites.keyDownEscape, "keydown Escape comparison stays Escape after the slot becomes W");
    check(sites.unsetModifierMask == kEntryVkEscape, "UnsetModifierMask consumes entry Escape after the slot becomes W");
    check(sites.keyUpEscape, "keyup Escape comparison stays Escape after the slot becomes W");
    check(live.vkCode == kW, "the live slot holds W, which the sites do not consume");
}

static void testStaleEscapeDoesNotWin() {
    LiveKbSlot live;
    live.vkCode = kW;
    const uint32_t entry = live.vkCode;
    overwrite(&live, kEntryVkEscape);

    const EntryVkConsumption sites = consumeEntryVk(entry);
    check(!sites.keyDownEscape, "a nested overwrite to Escape does not make the keydown comparison Escape");
    check(!sites.keyUpEscape, "a nested overwrite to Escape does not make the keyup comparison Escape");
    check(sites.setModifierMask == kW, "SetModifierMask still consumes W when the live slot says Escape");
    check(sites.unsetModifierMask == kW, "UnsetModifierMask still consumes W when the live slot says Escape");
}

static void testModifierEntry() {
    LiveKbSlot live;
    live.vkCode = kLShift;
    const uint32_t entry = live.vkCode;
    overwrite(&live, kStale);

    const EntryVkConsumption sites = consumeEntryVk(entry);
    check(sites.setModifierMask == kLShift, "SetModifierMask consumes the entry Left Shift, not 0xE6F6A73");
    check(sites.unsetModifierMask == kLShift, "UnsetModifierMask consumes the entry Left Shift, not 0xE6F6A73");
    check(!sites.keyDownEscape, "Left Shift is not a keydown Escape");
    check(!sites.keyUpEscape, "Left Shift is not a keyup Escape");
}

static void testSameCopyForAllSites() {
    const EntryVkConsumption sites = consumeEntryVk(kW);
    check(sites.setModifierMask == sites.unsetModifierMask, "keydown and keyup mask sites consume one copy");
    check(sites.keyDownEscape == sites.keyUpEscape, "keydown and keyup Escape sites consume one copy");
}

int main() {
    testReplayW();
    testEscapeEntry();
    testStaleEscapeDoesNotWin();
    testModifierEntry();
    testSameCopyForAllSites();
    std::printf("EntryVkReadTests: %d/%d passed\n", total - failures, total);
    return failures ? 1 : 0;
}
