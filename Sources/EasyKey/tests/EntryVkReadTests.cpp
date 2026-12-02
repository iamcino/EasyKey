/*----------------------------------------------------------
EasyKey - Vietnamese input for Windows 11.
Copyright (C) 2026 Cino

SPDX-License-Identifier: GPL-3.0-only

The four modifier and Escape sites consume the vk copied at hook entry
(app-core/EntryVkRead.h). A nested keyup overwrites the global keyboard
slot and does not restore it. That overwrite must not change what the
sites consume. The observed stale read on an engine replay of W was
0xE6F6A73; the entry vk was 0x57.

Six reads that sit after flushHeld consume the same entry vk, and the
scan and flags copied beside it. A nested overwrite of the live slot
must not change any of those six.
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
    uint32_t scanCode;
    uint32_t flags;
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

//Scan of W on a US keyboard, and a leftover scan that is not that key.
static const uint32_t kScanW = 0x11;
static const uint32_t kStaleScan = 0xE6;
//Physical key versus a nested injected extended key.
static const uint32_t kFlagsPhysical = 0;
static const uint32_t kStaleFlags = 0x11;

//The six post-flush reads, named by the hook lines Darius flagged.
//2521 held vk, 2522 held scan, 2523 held flags, 2543 printable, 2598 combat, 2609 chat.
static void testPostFlushReplayW() {
    LiveKbSlot live{};
    live.vkCode = kW;
    live.scanCode = kScanW;
    live.flags = kFlagsPhysical;
    const uint32_t entryVk = live.vkCode;
    const uint32_t entryScan = live.scanCode;
    const uint32_t entryFlags = live.flags;
    live.vkCode = kStale;
    live.scanCode = kStaleScan;
    live.flags = kStaleFlags;

    const PostFlushConsumption sites = consumePostFlushEntry(entryVk, entryScan, entryFlags);
    check(sites.heldVk == kW, "2521 held vk consumes entry 0x57, not the overwritten slot");
    check(sites.heldVk != live.vkCode, "2521 held vk does not consume the live slot");
    check(sites.heldScan == kScanW, "2522 held scan consumes the entry scan, not 0xE6");
    check(sites.heldScan != live.scanCode, "2522 held scan does not consume the live slot");
    check(sites.heldFlags == kFlagsPhysical, "2523 held flags consume the entry flags");
    check(sites.heldFlags != live.flags, "2523 held flags do not consume the live slot");
    check(sites.printableVk == kW, "2543 printable check consumes entry 0x57, not the overwritten slot");
    check(sites.printableVk != live.vkCode, "2543 printable check does not consume the live slot");
    check(sites.combatKeycode == kW, "2598 combat keycode consumes entry 0x57, not the overwritten slot");
    check(sites.combatKeycode != live.vkCode, "2598 combat keycode does not consume the live slot");
    check((sites.combatKeycode & 0xFFFF) == kW, "2598 keeps 0x57 in the low 16 bits");
    check((sites.combatKeycode & 0xFFFF) != 0x6A73, "2598 is not the low 16 bits of 0xE6F6A73");
    check(sites.chatKeycode == kW, "2609 chat keycode consumes entry 0x57, not the overwritten slot");
    check(sites.chatKeycode != live.vkCode, "2609 chat keycode does not consume the live slot");
    check((sites.chatKeycode & 0xFFFF) == kW, "2609 keeps 0x57 in the low 16 bits");
    check((sites.chatKeycode & 0xFFFF) != 0x6A73, "2609 is not the low 16 bits of 0xE6F6A73");
    check(live.vkCode == kStale && live.scanCode == kStaleScan && live.flags == kStaleFlags,
        "the live slot still holds the nested overwrite");
    check(sites.heldVk == sites.printableVk && sites.printableVk == sites.combatKeycode
        && sites.combatKeycode == sites.chatKeycode, "the four post-flush vk sites consume one copy");
}

//A vk-only overwrite must not move scan or flags, and must not move the vk sites.
static void testPostFlushVkOnly() {
    LiveKbSlot live{};
    live.vkCode = kW;
    live.scanCode = kScanW;
    live.flags = kFlagsPhysical;
    const uint32_t entryVk = live.vkCode;
    const uint32_t entryScan = live.scanCode;
    const uint32_t entryFlags = live.flags;
    live.vkCode = kStale;

    const PostFlushConsumption sites = consumePostFlushEntry(entryVk, entryScan, entryFlags);
    check(sites.heldVk == kW && sites.heldVk != live.vkCode, "2521 stays on entry W when only the live vk changes");
    check(sites.printableVk == kW && sites.printableVk != live.vkCode, "2543 stays on entry W when only the live vk changes");
    check(sites.combatKeycode == kW && sites.combatKeycode != live.vkCode, "2598 stays on entry W when only the live vk changes");
    check(sites.chatKeycode == kW && sites.chatKeycode != live.vkCode, "2609 stays on entry W when only the live vk changes");
    check(sites.heldScan == kScanW && sites.heldFlags == kFlagsPhysical, "2522 and 2523 stay on the entry scan and flags");
}

//A scan/flags overwrite must not move those sites onto the live slot when the vk matches.
static void testPostFlushScanFlagsOnly() {
    LiveKbSlot live{};
    live.vkCode = kW;
    live.scanCode = kScanW;
    live.flags = kFlagsPhysical;
    const uint32_t entryVk = live.vkCode;
    const uint32_t entryScan = live.scanCode;
    const uint32_t entryFlags = live.flags;
    live.scanCode = kStaleScan;
    live.flags = kStaleFlags;

    const PostFlushConsumption sites = consumePostFlushEntry(entryVk, entryScan, entryFlags);
    check(sites.heldVk == kW && sites.printableVk == kW, "vk sites stay on entry W when the live vk still says W");
    check(sites.combatKeycode == kW && sites.chatKeycode == kW, "game keycodes stay on entry W when the live vk still says W");
    check(sites.heldScan == kScanW && sites.heldScan != live.scanCode, "2522 does not consume the overwritten scan");
    check(sites.heldFlags == kFlagsPhysical && sites.heldFlags != live.flags, "2523 does not consume the overwritten flags");
}

//Left Shift entry. A nested overwrite to W must not become the consumed key.
static void testPostFlushShiftEntry() {
    LiveKbSlot live{};
    live.vkCode = kLShift;
    live.scanCode = 0x2A;
    live.flags = kFlagsPhysical;
    const uint32_t entryVk = live.vkCode;
    const uint32_t entryScan = live.scanCode;
    const uint32_t entryFlags = live.flags;
    live.vkCode = kW;
    live.scanCode = kScanW;
    live.flags = kStaleFlags;

    const PostFlushConsumption sites = consumePostFlushEntry(entryVk, entryScan, entryFlags);
    check(sites.heldVk == kLShift && sites.heldVk != live.vkCode, "2521 consumes entry Left Shift, not the nested W");
    check(sites.heldScan == 0x2A && sites.heldScan != live.scanCode, "2522 consumes the Shift scan, not the nested W scan");
    check(sites.heldFlags == kFlagsPhysical && sites.heldFlags != live.flags, "2523 consumes the Shift flags, not the nested flags");
    check(sites.printableVk == kLShift && sites.printableVk != live.vkCode, "2543 consumes entry Left Shift, not the nested W");
    check(sites.combatKeycode == kLShift && sites.combatKeycode != live.vkCode, "2598 consumes entry Left Shift, not the nested W");
    check(sites.chatKeycode == kLShift && sites.chatKeycode != live.vkCode, "2609 consumes entry Left Shift, not the nested W");
}

int main() {
    testReplayW();
    testEscapeEntry();
    testStaleEscapeDoesNotWin();
    testModifierEntry();
    testSameCopyForAllSites();
    testPostFlushReplayW();
    testPostFlushVkOnly();
    testPostFlushScanFlagsOnly();
    testPostFlushShiftEntry();
    std::printf("EntryVkReadTests: %d/%d passed\n", total - failures, total);
    return failures ? 1 : 0;
}
