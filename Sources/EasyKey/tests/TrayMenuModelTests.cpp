//
//  TrayMenuModelTests.cpp
//  EasyKey
//  Copyright (C) 2026 Cino
//  SPDX-License-Identifier: GPL-3.0-only
//
//  Characterization tests for the tray menu state machine (Unit 1).
//  Phase 1 pinned the menu as it shipped before the English row
//  (29/29 against the transcription). These cases pin the menu with
//  the English row: every mode has a row with a radio check, the
//  two-modes menu is Vietnamese + English, and the chord hint keeps
//  its pre-existing placement rule (the row of the mode the switch
//  key returns to, never the English row).
//

#include <cstdio>

#include "TrayMenuModel.h"

static int failures = 0;
static int total = 0;
static void check(bool cond, const char* label) {
    ++total;
    if (!cond) {
        ++failures;
        std::printf("FAIL [%s]\n", label);
    }
}

static bool rowsEqual(const std::vector<TrayModeRow>& got,
                      const std::vector<TrayModeRow>& want) {
    if (got.size() != want.size())
        return false;
    for (size_t i = 0; i < got.size(); ++i)
        if (got[i].mode != want[i].mode || got[i].checked != want[i].checked ||
            got[i].chordHint != want[i].chordHint)
            return false;
    return true;
}

int main() {
    //the mode derivation, one case per settings combination
    check(trayTypingMode(false, false) == 0, "mode: English");
    check(trayTypingMode(false, true) == 0, "mode: English keeps the mixed flag latent");
    check(trayTypingMode(true, false) == 1, "mode: Vietnamese");
    check(trayTypingMode(true, true) == 2, "mode: Mixed");

    //full menu (twoModesOnly off), hotkey present: VI, Mixed, English
    check(rowsEqual(trayModeRows(true, false, false, true),
                    {{1, true, true}, {2, false, false}, {0, false, false}}),
          "full menu, Vietnamese: VI checked + hint");
    check(rowsEqual(trayModeRows(true, true, false, true),
                    {{1, false, false}, {2, true, true}, {0, false, false}}),
          "full menu, Mixed: Mixed checked + hint");
    check(rowsEqual(trayModeRows(false, false, false, true),
                    {{1, false, true}, {2, false, false}, {0, true, false}}),
          "full menu, English: EN checked, hint waits on VI");
    check(rowsEqual(trayModeRows(false, true, false, true),
                    {{1, false, false}, {2, false, true}, {0, true, false}}),
          "full menu, English with latent mixed: EN checked, hint waits on Mixed");

    //full menu, no hotkey: no row carries a hint, checks unchanged
    check(rowsEqual(trayModeRows(true, true, false, false),
                    {{1, false, false}, {2, true, false}, {0, false, false}}),
          "full menu, no hotkey: checks unchanged, no hints");
    check(rowsEqual(trayModeRows(false, false, false, false),
                    {{1, false, false}, {2, false, false}, {0, true, false}}),
          "full menu, English, no hotkey: EN checked, no hints");

    //two-modes menu: Vietnamese + English rows only
    check(rowsEqual(trayModeRows(true, false, true, true),
                    {{1, true, true}, {0, false, false}}),
          "two modes, Vietnamese: VI checked + hint, EN plain");
    check(rowsEqual(trayModeRows(true, true, true, true),
                    {{1, true, true}, {0, false, false}}),
          "two modes, mixed flag set: VI row still the checked one");
    check(rowsEqual(trayModeRows(false, false, true, true),
                    {{1, false, true}, {0, true, false}}),
          "two modes, English: EN checked, hint stays on VI");
    check(rowsEqual(trayModeRows(false, false, true, false),
                    {{1, false, false}, {0, true, false}}),
          "two modes, no hotkey: EN checked, no hint");

    //invariants across the whole state space: exactly one checked row
    //(every mode has a row now), exactly one hinted row when a hotkey
    //exists and none when it does not, the hint never on English
    for (int language = 0; language <= 1; ++language)
        for (int mixed = 0; mixed <= 1; ++mixed)
            for (int two = 0; two <= 1; ++two)
                for (int hk = 0; hk <= 1; ++hk) {
                    const auto rows = trayModeRows(language != 0, mixed != 0,
                                                   two != 0, hk != 0);
                    int hints = 0, checks = 0;
                    bool hintOnEnglish = false;
                    for (const auto& row : rows) {
                        hints += row.chordHint ? 1 : 0;
                        checks += row.checked ? 1 : 0;
                        hintOnEnglish = hintOnEnglish || (row.chordHint && row.mode == 0);
                    }
                    check(checks == 1, "invariant: exactly one checked row");
                    check(hints == (hk ? 1 : 0), "invariant: hint count follows the hotkey");
                    check(!hintOnEnglish, "invariant: hint never on the English row");
                }

    std::printf("TrayMenuModelTests: %d/%d passed\n", total - failures, total);
    return failures == 0 ? 0 : 1;
}
