//
//  ImeGate.h
//  EasyKey
//  Copyright (C) 2026 Cino
//  SPDX-License-Identifier: GPL-3.0-only
//
//  Decides whether the "IME open" flag a window reports should make EasyKey
//  step aside. Some apps (PowerPoint on Windows 11) report the IME as open
//  while the active keyboard is a plain layout such as en-US, which made every
//  key pass through untouched. The flag only means a composing IME is active
//  when the layout's language is one that uses such an IME.
//

#ifndef ImeGate_h
#define ImeGate_h

#include <cstdint>

namespace ImeGate {
    constexpr uint16_t kLangChinese  = 0x04;
    constexpr uint16_t kLangJapanese = 0x11;
    constexpr uint16_t kLangKorean   = 0x12;
    constexpr uint16_t kLangVietnamese = 0x2A;

    // keyboardLangId: the low word of the foreground thread's HKL (its language id).
    // Vietnamese is kept: the Windows Vietnamese Telex keyboard composes on its
    // own, and typing through it and EasyKey at once doubles the marks.
    inline bool layoutUsesComposingIme(uint16_t keyboardLangId) {
        uint16_t primary = (uint16_t)(keyboardLangId & 0x3FF);
        return primary == kLangChinese || primary == kLangJapanese || primary == kLangKorean ||
            primary == kLangVietnamese;
    }

    // imeOpen: the IMC_GETOPENSTATUS answer from the window's default IME window.
    inline bool shouldBypassForIme(bool imeOpen, uint16_t keyboardLangId) {
        return imeOpen && layoutUsesComposingIme(keyboardLangId);
    }

    // The open-status query is a cross-process SendMessageTimeout on the hook
    // path, so its answer is cached per foreground thread and layout. The
    // cache refreshes when the thread or layout changes, when a key that can
    // toggle the IME goes by, and on mouse-up (the language bar toggles the
    // IME by mouse without a foreground change).
    enum class ImeCacheEvent { None, ToggleKey, MouseUp };

    struct ImeOpenCache {
        uint32_t threadId = 0;
        uint16_t langId = 0;
        bool valid = false;
        bool open = false;
    };

    inline bool imeCacheNeedsQuery(const ImeOpenCache& cache, uint32_t threadId, uint16_t langId, ImeCacheEvent event) {
        return !cache.valid || cache.threadId != threadId || cache.langId != langId || event != ImeCacheEvent::None;
    }
}

#endif /* ImeGate_h */
