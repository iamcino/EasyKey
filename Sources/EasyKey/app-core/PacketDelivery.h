//
//  PacketDelivery.h
//  EasyKey
//  Copyright (C) 2026 Cino
//  SPDX-License-Identifier: GPL-3.0-only
//
//  Whether the Windows hook may inject an engine packet (backspaces, then the
//  retyped characters). Pure decisions, no Win32 calls, so the tests can
//  exercise them.
//
//  A packet's backspaces are plain key events. The application combines them
//  with the modifiers that are down at that moment: with Ctrl down every
//  injected Backspace is Ctrl+Backspace (delete the whole word before the
//  caret), with Alt down it is Alt+Backspace (undo), and the Shift+Left the
//  Chromium fix sends first becomes Ctrl+Shift+Left (select the whole word) or
//  Win+Shift+Left (move the window). A packet of N backspaces then removes up
//  to N words instead of N characters, and its retyped characters are dropped
//  as shortcuts. So with Ctrl, Alt or Win down a packet is never injected.
//

#ifndef PacketDelivery_h
#define PacketDelivery_h

//true when a packet may be injected with these modifiers physically down
inline bool canInjectPacket(bool ctrlDown, bool altDown, bool winDown) {
    return !ctrlDown && !altDown && !winDown;
}

//the Chromium fix selects the last character (Shift+Left) so that the first
//backspace takes the browser's suggestion with it. That selection is only
//safe when the backspaces that consume it are really sent: the same range
//the hook's backspace loop uses. Outside it the selection would stay behind
//for the next key to delete.
inline bool canSelectForBackspaces(int backspaceCount, int maxBackspaces) {
    return backspaceCount > 0 && backspaceCount <= maxBackspaces;
}

//a packet is honored whole or dropped whole, never half. The engine's window
//is MAX_BUFF inserts, so a count of exactly MAX_BUFF is a real packet (a
//full-window word restored on Esc) and the hook sends its backspaces like any
//other. A count past the window cannot be honored: sending the replacement
//text without its backspaces would append the new word after the old one, so
//the hook drops the packet and forgets the session instead.
inline bool packetHonorable(int backspaceCount, int newCharCount, int maxBuff) {
    return backspaceCount >= 0 && backspaceCount <= maxBuff &&
           newCharCount >= 0 && newCharCount <= maxBuff;
}

//how a packet guards against a browser's suggestion before its backspaces.
//Chromium browsers (Chrome, Edge, Brave and forks that run as chrome.exe,
//such as Helium) select the last character with Shift+Left; other apps get
//an empty character (U+202F) and one more backspace.
//
//Inside a web page Chromium sends nothing extra: some page editors (the
//TikTok LIVE chat, issue 134) delete the selection and then one more
//character on that Backspace, so every packet ate the letter before the word
//("Tiếng Việt là" came out "iếngiệt à"). Pages handle plain backspaces;
//the suggestion the fix is for is the address bar's. When EasyKey cannot
//tell that focus is in a page, Chromium keeps the selection as before.
enum class BrowserSuggestionFix {
    None,        //send the packet's backspaces only
    SelectLast,  //Shift+Left first; the backspaces consume the selection
    EmptyChar    //send U+202F, then one more backspace than the packet's
};

// fixOn: the browser fixes are on (vFixBrowserOff is 0).
// packetGuarded: the packet takes the fix (its extCode is not 4).
// chromiumBrowser: the front app is a Chromium browser (_chromiumBrowser).
// focusInWebPage: the focused window is Chromium's web content window.
inline BrowserSuggestionFix browserSuggestionFix(bool fixOn, bool packetGuarded, bool chromiumBrowser,
                                                 bool focusInWebPage, int backspaceCount, int maxBackspaces) {
    if (!fixOn || !packetGuarded)
        return BrowserSuggestionFix::None;
    if (!chromiumBrowser)
        return BrowserSuggestionFix::EmptyChar;
    if (focusInWebPage || !canSelectForBackspaces(backspaceCount, maxBackspaces))
        return BrowserSuggestionFix::None;
    return BrowserSuggestionFix::SelectLast;
}

//the key retyped after a restore packet takes the case the engine used for
//the word: Shift XOR CapsLock. OR would retype it uppercase under
//Shift+CapsLock, where the keyboard and the engine both say lowercase.
inline bool restoreKeyIsCaps(bool shiftDown, bool capsLockOn) {
    return shiftDown != capsLockOn;
}

#endif /* PacketDelivery_h */
