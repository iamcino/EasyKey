/*----------------------------------------------------------
EasyKey - Vietnamese input for Windows 11.
Copyright (C) 2026 Cino

SPDX-License-Identifier: GPL-3.0-only

Codex right after Windows sign-in: Vietnamese typing and the switch key both
did nothing until the tray icon was clicked.

Codex is an Electron (Chromium) app. Every focus event in it schedules a
password-field probe and the state goes PENDING; the 60 ms deadline is armed
only when the probe worker begins that generation's attempt. Right after
sign-in the worker could sit for seconds in a cross-process UIA/MSAA call for
an older generation while the app built its accessibility tree. The newer
generations it had not begun never timed out, so the hook passed every key
raw, the switch key included, until the worker came back.

These checks lock the stall bound that ends such a pending state, and that it
keeps the existing rules:
 1. an unbegun generation now times out kPasswordPendingStallMs after it was
    scheduled (plus its debounce);
 2. the bound belongs to one generation: a newer schedule or a bump without
    one leaves it inert;
 3. keys held for the probe keep the answer-in-flight path;
 4. a password state never goes back to normal through it.
-----------------------------------------------------------*/
#include <cstdio>
#include <cstdint>

#include "../app-core/PasswordState.h"

static int total = 0, failures = 0;
static void check(bool ok, const char* label) {
    ++total;
    if (!ok) {
        ++failures;
        std::printf("FAIL [%s]\n", label);
    }
}

//the live order: generation 5 began at 1000 and its call hangs; Codex then
//moves focus at 1100 (generation 6), which the worker never begins
static void testUnbegunGenerationTimesOut() {
    const uint64_t armedFor5 = passwordPendingDeadlineOnAttemptStart(1000);
    const uint64_t stall6 = passwordStallDeadlineOnSchedule(1100, 0);
    check(stall6 == 1100 + kPasswordPendingStallMs, "1: the stall bound starts at scheduling");

    //the attempt deadline was armed for generation 5, so it never fires for 6
    check(!passwordAfterPendingTimeoutForAttempt(kStatePending, 5000, armedFor5, 5, 6).changesWord,
          "1: the attempt deadline of an older generation does not end generation 6");
    //before this change nothing else did: still pending seconds later
    check(!passwordAfterPendingStall(kStatePending, stall6 - 1, stall6, 6, 6).changesWord,
          "1: generation 6 stays pending until its stall bound");
    PasswordTransition t = passwordAfterPendingStall(kStatePending, stall6, stall6, 6, 6);
    check(t.changesWord && t.nextState == kStateNormal && t.nextSource == kSourceNone,
          "1: at the stall bound generation 6 falls back to normal");
    check(t.bumpGeneration && !t.answerStillInFlight && !t.markDirty,
          "1: with nothing held the late answer is dropped and the word being typed survives");
}

static void testDebounceExtendsTheBound() {
    const uint64_t stall = passwordStallDeadlineOnSchedule(2000, 40);
    check(stall == 2040 + kPasswordPendingStallMs, "1: the mouse-up debounce is added to the bound");
    check(!passwordAfterPendingStall(kStatePending, stall - 1, stall, 3, 3).changesWord,
          "1: not before the debounce plus the bound");
}

static void testBoundBelongsToOneGeneration() {
    const uint64_t stall = passwordStallDeadlineOnSchedule(3000, 0);
    check(!passwordAfterPendingStall(kStatePending, stall + 1000, stall, 7, 8).changesWord,
          "2: a newer schedule's pending state is not ended by the older bound");
    check(!passwordAfterPendingStall(kStatePending, stall + 1000, stall, kPasswordPendingNoGeneration,
              kPasswordPendingNoGeneration).changesWord,
          "2: no bound armed: nothing happens");
    check(!passwordAfterPendingStall(kStatePending, stall + 1000, kPasswordPendingDeadlineUnarmed, 7, 7).changesWord,
          "2: an unarmed tick never passes");
}

static void testHeldKeysKeepTheAnswerInFlight() {
    const uint64_t stall = passwordStallDeadlineOnSchedule(4000, 0);
    PasswordTransition t = passwordAfterPendingStall(kStatePending, stall, stall, 9, 9, true);
    check(t.changesWord && t.nextState == kStateNormal, "3: held keys: the state still goes normal");
    check(!t.bumpGeneration && t.answerStillInFlight,
          "3: held keys: the generation waits for the answer as with the attempt timeout");
}

static void testPasswordIsNeverLeft() {
    const uint64_t stall = passwordStallDeadlineOnSchedule(5000, 0);
    check(!passwordAfterPendingStall(kStatePassword, stall + 10000, stall, 4, 4).changesWord,
          "4: a password state is not ended by the stall bound");
    check(!passwordAfterPendingStall(kStateNormal, stall + 10000, stall, 4, 4).changesWord,
          "4: a normal state is left alone");
}

int main() {
    testUnbegunGenerationTimesOut();
    testDebounceExtendsTheBound();
    testBoundBelongsToOneGeneration();
    testHeldKeysKeepTheAnswerInFlight();
    testPasswordIsNeverLeft();
    std::printf("PendingStallTests: %d/%d passed\n", total - failures, total);
    return failures ? 1 : 0;
}
