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

The admissibility decision after that flush consumes the entry flags'
injected bit and the dwExtraInfo copied beside them. A replay-tagged
slot written after the entry capture must not change the decision for
a physical entry.
-----------------------------------------------------------*/
#include <cstdio>
#include <cstdint>
#include "../app-core/EntryVkRead.h"
#include "../app-core/HeldKeyAdmit.h"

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
    uint64_t extra;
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
    const uint64_t entryExtra = live.extra;
    live.vkCode = kStale;
    live.scanCode = kStaleScan;
    live.flags = kStaleFlags;

    const PostFlushConsumption sites = consumePostFlushEntry(entryVk, entryScan, entryFlags, entryExtra);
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
    check(!sites.admitInjected, "admissibility injected bit stays clear when the live flags become injected");
    check(sites.admitExtra == entryExtra, "admissibility extra stays the entry extra");
    check(sites.admitInjected != ((live.flags & kEntryFlagInjected) != 0),
        "admissibility does not take the injected bit from the live slot");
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
    const uint64_t entryExtra = live.extra;
    live.vkCode = kStale;

    const PostFlushConsumption sites = consumePostFlushEntry(entryVk, entryScan, entryFlags, entryExtra);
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
    const uint64_t entryExtra = live.extra;
    live.scanCode = kStaleScan;
    live.flags = kStaleFlags;

    const PostFlushConsumption sites = consumePostFlushEntry(entryVk, entryScan, entryFlags, entryExtra);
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
    const uint64_t entryExtra = live.extra;
    live.vkCode = kW;
    live.scanCode = kScanW;
    live.flags = kStaleFlags;

    const PostFlushConsumption sites = consumePostFlushEntry(entryVk, entryScan, entryFlags, entryExtra);
    check(sites.heldVk == kLShift && sites.heldVk != live.vkCode, "2521 consumes entry Left Shift, not the nested W");
    check(sites.heldScan == 0x2A && sites.heldScan != live.scanCode, "2522 consumes the Shift scan, not the nested W scan");
    check(sites.heldFlags == kFlagsPhysical && sites.heldFlags != live.flags, "2523 consumes the Shift flags, not the nested flags");
    check(sites.printableVk == kLShift && sites.printableVk != live.vkCode, "2543 consumes entry Left Shift, not the nested W");
    check(sites.combatKeycode == kLShift && sites.combatKeycode != live.vkCode, "2598 consumes entry Left Shift, not the nested W");
    check(sites.chatKeycode == kLShift && sites.chatKeycode != live.vkCode, "2609 consumes entry Left Shift, not the nested W");
}

//EASYKEY_REPLAY_ENGINE and EASYKEY_REPLAY_RAW. A flush via SendInput leaves
//one of these in the global slot, with LLKHF_INJECTED set.
static const uint64_t kReplayEngine = 0x4F4B5245;
static const uint64_t kReplayRaw = 0x4F4B5257;

//A physical entry is admissible. Overwriting the live slot with a replay
//tag must not change that decision. The inequality fails if the
//admissibility inputs are taken from the live slot.
static void testPostFlushAdmitPhysical() {
    LiveKbSlot live{};
    live.vkCode = kW;
    live.scanCode = kScanW;
    live.flags = kFlagsPhysical;
    live.extra = 0;
    const uint32_t entryVk = live.vkCode;
    const uint32_t entryScan = live.scanCode;
    const uint32_t entryFlags = live.flags;
    const uint64_t entryExtra = live.extra;
    live.vkCode = kStale;
    live.scanCode = kStaleScan;
    live.flags = kEntryFlagInjected;
    live.extra = kReplayEngine;

    const PostFlushConsumption sites = consumePostFlushEntry(entryVk, entryScan, entryFlags, entryExtra);
    const bool fromEntryOff = heldKeyAdmissible(sites.admitInjected, sites.admitExtra, false);
    const bool fromLiveEngine = heldKeyAdmissible((live.flags & kEntryFlagInjected) != 0, live.extra, false);
    const bool fromEntryOn = heldKeyAdmissible(sites.admitInjected, sites.admitExtra, true);
    live.extra = kReplayRaw;
    const bool fromLiveRaw = heldKeyAdmissible((live.flags & kEntryFlagInjected) != 0, live.extra, false);
    const bool fromLiveEngineOn = heldKeyAdmissible((live.flags & kEntryFlagInjected) != 0, kReplayEngine, true);
    check(!sites.admitInjected, "admissibility injected bit is the physical entry");
    check(sites.admitExtra == 0, "admissibility extra is the physical entry");
    check(sites.admitExtra != kReplayEngine, "admissibility extra is not the engine replay tag");
    check(sites.admitExtra != kReplayRaw, "admissibility extra is not the raw replay tag");
    check(fromEntryOff, "a physical entry is admitted");
    check(!fromLiveEngine, "an engine-replay live slot would reject the key");
    check(!fromLiveRaw, "a raw-replay live slot would reject the key");
    check(fromEntryOff != fromLiveEngine, "an engine-replay slot must not change the admission decision for a physical entry");
    check(fromEntryOff != fromLiveRaw, "a raw-replay slot must not change the admission decision for a physical entry");
    check(fromEntryOn, "a physical entry is admitted with the rig switch on");
    check(!fromLiveEngineOn, "an engine-replay slot is still rejected with the rig switch on");
    check(fromEntryOn != fromLiveEngineOn, "the rig switch does not let the replay-tagged slot decide a physical entry");
}

//A rig-marked entry stays admissible when the switch is on, even if the
//live slot is then a replay. Switch off rejects both, so the decision
//check is the switch-on pair.
static void testPostFlushAdmitRigMarked() {
    LiveKbSlot live{};
    live.vkCode = kW;
    live.scanCode = kScanW;
    live.flags = kEntryFlagInjected;
    live.extra = EASYKEY_RIG_MARKER;
    const uint32_t entryVk = live.vkCode;
    const uint32_t entryScan = live.scanCode;
    const uint32_t entryFlags = live.flags;
    const uint64_t entryExtra = live.extra;
    live.flags = kEntryFlagInjected;
    live.extra = kReplayEngine;

    const PostFlushConsumption sites = consumePostFlushEntry(entryVk, entryScan, entryFlags, entryExtra);
    const bool fromEntry = heldKeyAdmissible(sites.admitInjected, sites.admitExtra, true);
    const bool fromLive = heldKeyAdmissible((live.flags & kEntryFlagInjected) != 0, live.extra, true);
    check(sites.admitInjected, "a rig-marked entry keeps its injected bit");
    check(sites.admitExtra == EASYKEY_RIG_MARKER, "admissibility extra is the rig marker copied at entry");
    check(sites.admitExtra != live.extra, "admissibility extra is not the replay tag left in the live slot");
    check(fromEntry, "a rig-marked entry is admitted when the switch is on");
    check(!fromLive, "the replay-tagged live slot would reject the rig-marked entry");
    check(fromEntry != fromLive, "a replay-tagged slot must not change the admission decision for a rig-marked entry");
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
    testPostFlushAdmitPhysical();
    testPostFlushAdmitRigMarked();
    std::printf("EntryVkReadTests: %d/%d passed\n", total - failures, total);
    return failures ? 1 : 0;
}
