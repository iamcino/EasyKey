/*----------------------------------------------------------
EasyKey - Vietnamese input for Windows 11.
Copyright (C) 2026 Cino

SPDX-License-Identifier: GPL-3.0-only

Chromium address bar, Ctrl+T at full speed: the first key typed in the new
tab can reach Chrome while the password-field probe is still pending. A
pending state passes keys raw, past the engine, so the engine never sees
that key; on the next key the hook resets the typing session. "address"
then becomes "ađress" (the engine's word starts at "dd") and "www." loses
its first w.

Live order (omnibox-live/step10-p2-keylog.txt, t=89227265..89227812):
  Ctrl+T -> focus event for the new tab's page (child=-147): probe, PENDING
         -> 'a' down: PENDING, passed raw (Chrome puts it in the address bar)
         -> focus event for the address bar (child=-273): probe again, PENDING
         -> 'a' up: passed raw
         -> the probe says "not a password": NORMAL
         -> 'd': the hook resets the session, then the engine sees "d"

These checks lock that behaviour, and the password-field protection that
any change to it must keep:
 1. what the engine does with and without the raw-passed first key;
 2. the password decisions along the live order (app-core/PasswordState);
 3. the password-field protection: a password state never goes back to
    normal on its own, so keys typed into a password field stay raw.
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

static Uint16 keyOf(char c) {
    switch (c) {
        case 'a': return KEY_A;
        case 'd': return KEY_D;
        case 'e': return KEY_E;
        case 'r': return KEY_R;
        case 's': return KEY_S;
        case 'w': return KEY_W;
        case '.': return KEY_DOT;
    }
    return 0;
}
static void type(const char* text) {
    for (int i = 0; text[i]; i++)
        vKeyHandleEvent(vKeyEvent::Keyboard, vKeyEventState::KeyDown, keyOf(text[i]), evConfig(), 0, false);
}
//Ctrl+T: the hook hands the engine the letter with otherControlKey set
static void ctrlT() {
    vKeyHandleEvent(vKeyEvent::Keyboard, vKeyEventState::KeyDown, KEY_T, evConfig(), 0, true);
}
static void fresh() {
    vKeyHandleEvent(vKeyEvent::Mouse, vKeyEventState::MouseDown, 0, evConfig());
    startNewSession();
    vStartSentence();
}
//what the hook does on the first key after a key went past the engine
//(_inputBypassedEngine -> resetTypingSessionOnHookThread)
static void hookSessionReset() {
    startNewSession();
    vStartSentence();
}
static bool passedThrough() {
    return hook->code == vDoNothing;
}

int main() {
    hook = (vKeyHookState*)vKeyInit();

    //1. the engine: the second d of "address" with and without the first key
    fresh(); ctrlT();
    type("ad"); type("d");
    check(passedThrough(), "no race: the engine saw the a, the second d of address passes through");

    fresh(); ctrlT();
    hookSessionReset(); //the a went past the engine while pending
    type("d"); type("d");
    check(hook->code == vWillProcess && hook->backspaceCount == 1 && hook->newCharCount == 1,
          "now: race, the a went past the engine, dd becomes d-stroke (live: adress)");

    fresh(); ctrlT();
    type("w");
    check(!passedThrough(), "no race: the engine converts the first w of www.");

    fresh(); ctrlT();
    hookSessionReset(); //the first w went past the engine while pending
    type("w");
    check(!passedThrough(), "now: race, the engine converts the second w as if it were the first (live: ww.)");

    //2. the password decisions along the live order
    //Ctrl+T, the page's focus event: from normal, a probe, pending, not dirty
    PasswordSchedule page = passwordOnProbeScheduled(kStateNormal, true, 1000);
    check(page.schedule && page.deadline == kPasswordPendingDeadlineUnarmed,
          "the new tab's page focus event schedules a probe and leaves the 60 ms deadline unarmed");
    check(!passwordScheduleMarksDirty(kStateNormal), "going pending from normal is not dirty");
    //the 'a' arrives while pending: the hook passes keys raw for any state but normal
    check(getPasswordState(makePasswordStateWord(kStatePending, kSourceNone)) != kStateNormal,
          "now: a key during the page probe is passed raw (state is not normal)");
    //the address bar's focus event: a new tab's address bar is not the field last typed in
    PasswordSchedule omnibox = passwordOnProbeScheduled(kStatePending, true, 1016);
    check(omnibox.schedule && omnibox.deadline == kPasswordPendingDeadlineUnarmed,
          "the address bar's focus event probes again without arming the 60 ms deadline");
    check(!passwordAfterPendingTimeoutForAttempt(kStatePending, 1016 + kPasswordPendingTimeoutMs,
              omnibox.deadline, kPasswordPendingNoGeneration, 16).changesWord,
          "until the worker starts this generation, the pending state does not time out");
    uint64_t armed = passwordPendingDeadlineOnAttemptStart(2000);
    check(armed == 2000 + kPasswordPendingTimeoutMs,
          "the worker start arms a 60 ms deadline from that moment");
    check(!passwordAfterPendingTimeoutForAttempt(kStatePending, 2059, armed, 16, 16).changesWord,
          "before that deadline the state stays pending");
    PasswordTransition startedLate = passwordAfterPendingTimeoutForAttempt(kStatePending, 2060, armed, 16, 16);
    check(startedLate.changesWord && startedLate.nextState == kStateNormal && startedLate.bumpGeneration && !startedLate.markDirty,
          "60 ms after the worker starts, an unanswered probe falls back to normal");
    check(!passwordAfterPendingTimeoutForAttempt(kStatePending, 2060, armed, 15, 16).changesWord,
          "a deadline armed for an older generation does not time out the current one");
    check(!passwordFocusReturnsToTypingField(kStatePending, false, false, true, false),
          "a new tab's address bar is not the field last typed in: no fast path");
    check(!passwordScheduleMarksDirty(kStatePending), "the second probe is not dirty");
    //the probe says not a password: normal, not dirty; the hook's own bypass flag resets the session
    PasswordTransition notPassword = passwordAfterProbeResult(kStatePending, false, 2);
    check(notPassword.changesWord && notPassword.nextState == kStateNormal && !notPassword.markDirty,
          "the address bar settles normal without dirty (the reset comes from the raw-passed key)");
    //or the probe does not answer in time: normal, the late answer is discarded
    PasswordTransition late = passwordAfterPendingTimeout(kStatePending, 1076, 1076);
    check(late.changesWord && late.nextState == kStateNormal && late.bumpGeneration,
          "a probe that does not answer within 60 ms falls back to normal and drops the late answer");
    check(!passwordAfterPendingTimeout(kStatePending, 1075, 1076).changesWord,
          "before the deadline the state stays pending");

    //3. the password-field protection
    PasswordTransition isPassword = passwordAfterProbeResult(kStatePending, true, 2);
    check(isPassword.changesWord && isPassword.nextState == kStatePassword && isPassword.markDirty,
          "password: a pending probe that finds a password field goes password and resets the session");
    check(getPasswordState(makePasswordStateWord(kStatePassword, 2)) != kStateNormal,
          "password: keys typed into a password field are passed raw");
    check(!passwordAfterProbeResult(kStatePassword, false, 2).changesWord,
          "password: a later not-password result never downgrades a password field");
    check(!passwordAfterPendingTimeout(kStatePassword, 99999, 1076).changesWord,
          "password: the pending timeout never touches a password field");
    check(!passwordOnProbeScheduled(kStatePassword, false, 2000).schedule,
          "password: a mouse re-probe on the same field keeps the password state");
    check(!passwordFocusReturnsToTypingField(kStatePassword, false, false, true, true),
          "password: the address-bar fast path never leaves a password field");
    PasswordTransition normalToPassword = passwordAfterProbeResult(kStateNormal, true, 3);
    check(normalToPassword.changesWord && normalToPassword.nextState == kStatePassword && normalToPassword.markDirty,
          "password: a late password result upgrades a normal state");
    check(passwordFocusLeaveMarksDirty(kStatePassword) && passwordScheduleMarksDirty(kStatePassword),
          "password: leaving a password field resets the session (no password key stays in the engine)");
    check(passwordResetWhenUiaDisabled(kStatePending, kSourceNone) &&
          !passwordResetWhenUiaDisabled(kStatePassword, kSourceWin32),
          "password: turning UIA off drops pending, keeps a Win32 password box");

    //4. which state sends held keys through the engine. The queue already
    //locks the flush for each answer; this is how the hook picks the answer
    //from the state word and the generation the probe answered for
    check(passwordResolution(kStatePending, 16, 16) == PasswordResolution::Pending,
          "pending stays pending even when a generation was recorded");
    check(passwordResolution(kStatePassword, 16, 16) == PasswordResolution::Password,
          "a password state resolves as password even when generations match");
    check(passwordResolution(kStateNormal, 16, 16) == PasswordResolution::NotPasswordAnswered,
          "normal, and the not-password answer is for the current generation: through the engine");
    check(passwordResolution(kStateNormal, 15, 16) == PasswordResolution::NormalUnconfirmed,
          "normal, but the answer is for an older generation: unconfirmed, held keys stay raw");
    check(passwordResolution(kStateNormal, ~uint64_t{0}, 16) == PasswordResolution::NormalUnconfirmed,
          "normal with no not-password answer recorded (timeout, dropped probe): unconfirmed");

    std::printf("PendingRaceTests: %d/%d passed\n", total - failures, total);
    return failures == 0 ? 0 : 1;
}
