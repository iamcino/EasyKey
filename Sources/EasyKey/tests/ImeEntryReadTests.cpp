// Copyright (C) 2026 Cino
// SPDX-License-Identifier: GPL-3.0-only
// Model only the hook ordering, not Win32 SendInput execution. CMake extracts
// the actual toggleKey statement from EasyKey.cpp so master fails on its own
// shared read, rather than on an independently written stale implementation.
#include "../app-core/ImeGate.h"
#include <cstdint>
#include <initializer_list>
#include <cstdio>

static constexpr uint32_t VK_PROCESSKEY = 0xE5, VK_SPACE = 0x20, VK_OEM_3 = 0xC0;
static constexpr uint32_t VK_CONTROL = 0x11, VK_MENU = 0x12;
static bool controlDown, altDown;
static int GetAsyncKeyState(uint32_t vk) {
    return ((vk == VK_CONTROL && controlDown) || (vk == VK_MENU && altDown)) ? 0x8000 : 0;
}
struct KeyboardSlot { uint32_t vkCode; };

int main() {
    using namespace ImeGate;
    const struct { uint32_t vk; bool ctrl; bool alt; } entries[] = {
        {VK_PROCESSKEY,false,false}, {VK_SPACE,true,false}, {VK_OEM_3,false,true},
        {VK_SPACE,false,false}, {VK_OEM_3,false,false}, {0x57,false,false}
    };
    int checks = 0, failed = 0;
    for (bool open : {false, true}) {
        for (auto entry : entries) {
            for (uint32_t nestedVk : {uint32_t(0x57), VK_PROCESSKEY}) {
                KeyboardSlot physical{entry.vk}, nested{nestedVk};
                KeyboardSlot* keyboardData = &physical;
                const uint32_t entryVkCode = keyboardData->vkCode;
                controlDown = entry.ctrl;
                altDown = entry.alt;
                // flushHeld -> SendInput -> nested hook assigns the shared pointer.
                // It is not restored when that nested call returns.
                keyboardData = &nested;
                #include "ImeToggleStatement.inc"
                const ImeCacheEvent event = toggleKey ? ImeCacheEvent::ToggleKey : ImeCacheEvent::None;
                const ImeOpenCache cache{7,0x0411,true,open};
                const bool expected = entry.vk == VK_PROCESSKEY ||
                    (entry.vk == VK_SPACE && entry.ctrl) || (entry.vk == VK_OEM_3 && entry.alt);
                ++checks;
                if (imeCacheNeedsQuery(cache,7,0x0411,event) != expected) {
                    ++failed;
                    std::printf("FAIL entry=%02X nested=%02X ctrl=%d alt=%d open=%d: query=%d expected=%d\n",
                        entryVkCode, nestedVk, entry.ctrl, entry.alt, open, !expected, expected);
                }
            }
        }
    }
    std::printf("%d/%d IME entry-read decisions passed\n", checks-failed, checks);
    return failed ? 1 : 0;
}
