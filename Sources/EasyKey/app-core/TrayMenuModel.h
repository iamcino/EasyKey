//
//  TrayMenuModel.h
//  EasyKey
//  Copyright (C) 2026 Cino
//  SPDX-License-Identifier: GPL-3.0-only
//
//  Pure model of the tray menu's mode rows: which rows exist, which one
//  carries the radio check, and which one carries the switch-key chord
//  hint. Extracted from the Win32 layer (SystemTrayHelper.cpp) so the
//  menu state machine can be characterized in tests: the mode is
//  derived from the persisted settings exactly as TYPING_MODE derives
//  it in stdafx.h. Unit 1 (UI improvements) added the English row here:
//  every mode now has its own row with a radio check, and the
//  two-modes menu is Vietnamese + English.
//

#ifndef TrayMenuModel_h
#define TrayMenuModel_h

#include <vector>

//One mode row of the tray menu, in menu order.
struct TrayModeRow {
    //the TYPING_MODE value this row selects: 0 English, 1 Vietnamese, 2 Mixed
    int mode;
    //radio check: this row is the current mode
    bool checked;
    //the switch-key chord hint is appended to this row's text
    bool chordHint;
};

//The current typing mode, exactly as TYPING_MODE derives it from the
//persisted settings: Vietnamese when vLanguage is set (Mixed when
//vMixedEnglish is also set), English otherwise.
int trayTypingMode(bool language, bool mixedEnglish);

//The mode rows the tray menu shows for this state, in menu order:
//Vietnamese, Mixed (only when twoModesOnly is off), English. Exactly
//one row is checked - the current mode. The chord hint sits on the
//row of the mode the switch key returns to (Mixed when vMixedEnglish,
//else Vietnamese; in the two-modes menu always the Vietnamese row),
//never on the English row.
std::vector<TrayModeRow> trayModeRows(bool language, bool mixedEnglish,
                                      bool twoModesOnly, bool hasHotKey);

#endif /* TrayMenuModel_h */
