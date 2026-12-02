//
//  EntryVkRead.h
//  EasyKey
//  Copyright (C) 2026 Cino
//  SPDX-License-Identifier: GPL-3.0-only
//
//  The low-level keyboard hook copies vkCode at entry. A nested keyup stores
//  its own lParam in the global keyboard pointer and does not restore it, so
//  a later read of that pointer can see a freed slot (observed 0xE6F6A73 on
//  an engine replay of W, whose entry vk is 0x57).
//
//  Four sites must consume the entry copy, the same value _keycode already
//  stores, and must not re-read the global:
//    SetModifierMask, the keydown Escape comparison,
//    UnsetModifierMask, the keyup Escape comparison.
//  updateModifierMaskOnly does the same two reads on the game path and takes
//  the same copy.
//
//  Six further reads sit after flushHeld. That flush's SendInput re-enters
//  the hook and overwrites the global. They consume the same entry vk, plus
//  the scan and flags copied beside it at hook entry:
//    the held-key vk, scan, and flags,
//    the printable-content check,
//    the game-combat keycode store, the game-chat keycode store.
//  The admissibility decision after that flush consumes the entry flags'
//  injected bit and the dwExtraInfo copied beside them. A replay left in
//  the global slot is not an input to that decision.
//
//  Pure: no Windows headers. The Win32 layer passes the entry copies in.
//

#ifndef EntryVkRead_h
#define EntryVkRead_h

#include <cstdint>

//VK_ESCAPE. Numeric so this header stays free of Windows.h.
static const uint32_t kEntryVkEscape = 0x1B;

//LLKHF_INJECTED. Numeric so this header stays free of Windows.h.
static const uint32_t kEntryFlagInjected = 0x10;

//What the four sites consume for the hook call that captured entryVkCode.
struct EntryVkConsumption {
    uint32_t setModifierMask = 0;
    bool keyDownEscape = false;
    uint32_t unsetModifierMask = 0;
    bool keyUpEscape = false;
};

//entryVkCode is the copy taken at hook entry. A live vk overwritten by a
//nested call is not an input: the sites must not read it.
inline EntryVkConsumption consumeEntryVk(uint32_t entryVkCode) {
    EntryVkConsumption sites;
    sites.setModifierMask = entryVkCode;
    sites.keyDownEscape = entryVkCode == kEntryVkEscape;
    sites.unsetModifierMask = entryVkCode;
    sites.keyUpEscape = entryVkCode == kEntryVkEscape;
    return sites;
}

//What the post-flush sites consume. flushHeld re-enters the hook.
//admitInjected and admitExtra are the inputs of the admissibility decision.
struct PostFlushConsumption {
    uint32_t heldVk = 0;
    uint32_t heldScan = 0;
    uint32_t heldFlags = 0;
    uint32_t printableVk = 0;
    uint32_t combatKeycode = 0;
    uint32_t chatKeycode = 0;
    bool admitInjected = false;
    uint64_t admitExtra = 0;
};

//entryVkCode, entryScanCode, entryFlags, and entryExtraInfo are the copies
//taken at hook entry. A live slot overwritten by a nested call is not an input.
inline PostFlushConsumption consumePostFlushEntry(uint32_t entryVkCode, uint32_t entryScanCode, uint32_t entryFlags, uint64_t entryExtraInfo) {
    PostFlushConsumption sites;
    sites.heldVk = entryVkCode;
    sites.heldScan = entryScanCode;
    sites.heldFlags = entryFlags;
    sites.printableVk = entryVkCode;
    sites.combatKeycode = entryVkCode;
    sites.chatKeycode = entryVkCode;
    sites.admitInjected = (entryFlags & kEntryFlagInjected) != 0;
    sites.admitExtra = entryExtraInfo;
    return sites;
}

#endif /* EntryVkRead_h */
