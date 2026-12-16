//
//  EditEnter.h
//  EasyKey
//  Copyright (C) 2026 Cino
//  SPDX-License-Identifier: GPL-3.0-only
//
//  What Enter does in a text box of an EasyKey window (Shortcut list, Convert
//  tool). Enter there runs the window's action: in the Shortcut list it adds
//  or saves the shortcut.
//
//  Enter that confirms an IME composition (a Japanese, Chinese or Korean
//  candidate, or the Windows Vietnamese keyboard's word) belongs to the IME:
//  it commits the text and must not also add or save. A held Enter repeats
//  its key down; only the first press runs the action, so one press is one
//  add or save.
//

#ifndef EditEnter_h
#define EditEnter_h

enum class EditEnterAction {
    Activate, //run the window's Enter action once
    ToIme,    //leave the key to the edit and its IME so the composition is committed
    Ignore    //a repeat of a held Enter: swallow it, the first press already acted
};

// isRepeat: the key was already down (bit 30 of WM_KEYDOWN's lParam).
// composing: the edit's input context holds an uncommitted composition string.
inline EditEnterAction editEnterAction(bool isRepeat, bool composing) {
    if (composing)
        return EditEnterAction::ToIme;
    if (isRepeat)
        return EditEnterAction::Ignore;
    return EditEnterAction::Activate;
}

#endif /* EditEnter_h */
