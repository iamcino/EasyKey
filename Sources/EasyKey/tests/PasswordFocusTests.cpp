/*----------------------------------------------------------
EasyKey - Vietnamese input for Windows 11.
Copyright (C) 2026 Cino

SPDX-License-Identifier: GPL-3.0-only

Chromium address bar, EV mode: "ww" gave "ưư" and "address bar" stayed
"address bả" at the space. The engine converts both correctly; the hook
resets the typing session between two keys. A browser focus event (the
address bar or the page of a new tab) counts as web content, so the
password-field check probes it, and every probe that says "not a password"
marks the state dirty: the next key starts a new session and the engine
forgets the word it was building.

 1. what a session reset between two keys does to the word (engine);
 2. the password decisions that make a not-password probe reset the
    session (app-core/PasswordState).
-----------------------------------------------------------*/
#include <cstdio>
#include "../engine/Engine.h"
#include "../app-core/PasswordState.h"

static int total = 0, failures = 0;
static void check(bool ok, const char* label) {
    ++total;
    if (!ok) {
        ++failures;
        std::printf("FAIL [%s]\n", label);
    }
}

static vKeyHookState* hook = nullptr;

//Telex, Unicode, EV (mixed English-Vietnamese) on: the reporter's settings
static vKeyConfig evConfig() {
    vKeyConfig cfg;
    cfg.language = 1;
    cfg.mixedEnglish = 1;
    cfg.inputType = 0;
    cfg.codeTable = 0;
    cfg.checkSpelling = 1;
    cfg.restoreIfWrongSpelling = 1;
    cfg.useModernOrthography = 0;
    cfg.useMacro = 0;
    cfg.freeMark = 0;
    cfg.quickTelex = 0;
    cfg.fixRecommendBrowser = 1;
    return cfg;
}

static void key(Uint16 code) {
    vKeyHandleEvent(vKeyEvent::Keyboard, vKeyEventState::KeyDown, code, evConfig(), 0, false);
}
static void fresh() {
    vKeyHandleEvent(vKeyEvent::Mouse, vKeyEventState::MouseDown, 0, evConfig());
    startNewSession();
    vStartSentence();
}
//what the hook does when the password state is dirty (resetTypingSessionOnHookThread)
static void hookSessionReset() {
    startNewSession();
    vStartSentence();
}
static bool packetIs(Byte code, int backspaces, int newChars) {
    return hook->code == code && hook->backspaceCount == backspaces && hook->newCharCount == newChars;
}
//charData is stored last character first
static bool lastCharIs(Uint32 unicode) {
    return hook->newCharCount > 0 && (hook->charData[0] & 0xFFFF) == unicode;
}

int main() {
    hook = (vKeyHookState*)vKeyInit();

    //1. the engine side
    fresh();
    key(KEY_W);
    check(packetIs(vWillProcess, 0, 1) && lastCharIs(0x01B0), "w alone gives u+horn");
    key(KEY_W);
    check(packetIs(vWillProcess, 1, 1), "a second w in the same session undoes it: one backspace, retype w");

    fresh();
    key(KEY_W);
    hookSessionReset();
    key(KEY_W);
    check(packetIs(vWillProcess, 0, 1) && lastCharIs(0x01B0), "a session reset between the two w makes the second one u+horn too: ww shows as u+horn twice");

    fresh();
    key(KEY_B); key(KEY_A); key(KEY_R);
    check(packetIs(vWillProcess, 1, 1), "bar mid-word: r is the hoi tone on a");
    key(KEY_SPACE);
    check((hook->code == vRestore || hook->code == vRestoreAndStartNewSession) && hook->backspaceCount == 2 && hook->newCharCount == 3,
          "EV: the space gives bar back (two backspaces, retype b a r)");

    fresh();
    key(KEY_B); key(KEY_A); key(KEY_R);
    hookSessionReset();
    key(KEY_SPACE);
    check(hook->code == vDoNothing, "a session reset before the space: nothing to give back, the hoi tone stays");

    //2. the password-field decisions, locked as they are now
    //a browser focus event on the address bar while the state is normal: the probe is scheduled
    check(passwordOnProbeScheduled(kStateNormal, true, 1000).schedule, "an address-bar focus event schedules a probe");
    check(passwordScheduleMarksDirty(kStateNormal), "now: going pending from normal marks the state dirty");
    PasswordTransition notPassword = passwordAfterProbeResult(kStatePending, false, 2);
    check(notPassword.changesWord && notPassword.nextState == kStateNormal && notPassword.markDirty,
          "now: a not-password probe result marks the state dirty");
    PasswordTransition timeout = passwordAfterPendingTimeout(kStatePending, 1060, 1060);
    check(timeout.changesWord && timeout.nextState == kStateNormal && timeout.markDirty && timeout.bumpGeneration,
          "now: a pending probe that times out marks the state dirty");
    bool addressBarResets = passwordScheduleMarksDirty(kStateNormal) || notPassword.markDirty;
    check(addressBarResets, "now: a focus event that turns out not to be a password field resets the typing session");
    check(passwordFocusLeaveMarksDirty(kStatePending), "now: focus leaving to a plain control while pending resets the session");

    //unchanged by the fix: leaving a password field always resets, a pending
    //state that is pending again does not, and a password result is password
    check(passwordScheduleMarksDirty(kStatePassword), "leaving a password field for a new probe resets the session");
    check(!passwordScheduleMarksDirty(kStatePending), "a probe rescheduled while pending is not dirty again");
    check(passwordFocusLeaveMarksDirty(kStatePassword), "focus leaving a password field resets the session");
    check(!passwordFocusLeaveMarksDirty(kStateNormal), "focus moving between plain controls does not reset the session");
    PasswordTransition isPassword = passwordAfterProbeResult(kStatePending, true, 2);
    check(isPassword.changesWord && isPassword.nextState == kStatePassword && isPassword.nextSource == 2,
          "a password probe result settles pending as password");

    std::printf("%d/%d password focus tests passed\n", total - failures, total);
    return failures == 0 ? 0 : 1;
}
