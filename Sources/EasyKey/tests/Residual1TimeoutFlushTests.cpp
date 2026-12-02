/*----------------------------------------------------------
EasyKey - Vietnamese input for Windows 11.
Copyright (C) 2026 Cino

SPDX-License-Identifier: GPL-3.0-only

Characterization of the residual-1 timeout-to-flush decision
(R1-VERDICT.md, branch viktor/residual1-diag @14d0355), before
that decision changes. The five cases the verdict separates:

  1. timeout with keys still held
  2. timeout with an empty queue
  3. answer before the timeout
  4. answer after the timeout
  5. backstop expiry while the probe is still pending

Numbers follow the captured trials: generation 75 (r14), 124 (r24),
101 (a pass). The stale-drop comparison is the generation mismatch
passwordResolution already applies; this file does not reimplement it.
-----------------------------------------------------------*/
#include <cstdio>
#include <cstdint>

#include "../app-core/HeldKeyQueue.h"
#include "../app-core/PasswordState.h"

static int total = 0, failures = 0;
static void check(bool ok, const char* label) {
    ++total;
    if (!ok) {
        ++failures;
        std::printf("FAIL [%s]\n", label);
    }
}

static HeldKey down(uint32_t vk) { HeldKey k; k.vkCode = vk; k.scanCode = vk; return k; }
static HeldKey up(uint32_t vk) { HeldKey k = down(vk); k.keyUp = true; return k; }
static const uint32_t W = 0x57;
static const HeldKeyKind P = HeldKeyKind::Printable;

static HeldResolution heldOf(PasswordResolution resolution) {
    switch (resolution) {
    case PasswordResolution::Pending:
        return HeldResolution::Pending;
    case PasswordResolution::Password:
        return HeldResolution::Password;
    case PasswordResolution::NotPasswordAnswered:
        return HeldResolution::NotPasswordAnswered;
    case PasswordResolution::NormalUnconfirmed:
    default:
        return HeldResolution::NormalUnconfirmed;
    }
}

// r14: both W edges held under generation 75. The timeout fires 2 ms after
// the deadline, clears PENDING, bumps the generation, and the same tick
// flushes route=raw because the resolution is NormalUnconfirmed.
static void testTimeoutWithHeldKeys() {
    const uint64_t gen = 75;
    const uint64_t holdAt = 1000;
    const uint64_t attempt = 1141;
    const uint64_t deadline = passwordPendingDeadlineOnAttemptStart(attempt);
    const uint64_t now = deadline + 2;

    HeldKeyQueue q;
    check(q.admit(down(W), P, false, true, holdAt) == HeldAdmit::Hold, "1: W down held while pending");
    check(q.admit(up(W), P, false, true, holdAt + 62) == HeldAdmit::Hold, "1: W up held while pending");
    check(q.heldWhilePending() && q.size() == 2, "1: both edges held for the probe");

    PasswordTransition t = passwordAfterPendingTimeoutForAttempt(kStatePending, now, deadline, gen, gen);
    check(t.changesWord && t.nextState == kStateNormal && !t.markDirty && t.bumpGeneration,
          "1: timeout with held keys clears PENDING and bumps the generation");
    uint64_t genAfter = t.bumpGeneration ? gen + 1 : gen;
    PasswordResolution res = passwordResolution(t.nextState, ~uint64_t{0}, genAfter);
    check(res == PasswordResolution::NormalUnconfirmed,
          "1: timeout with held keys is unconfirmed, the answer has not been applied");
    HeldFlush f = q.poll(heldOf(res), now);
    check(f.route == HeldRoute::Raw && f.keys.size() == 2,
          "1: timeout with held keys raw-flushes the held W on that tick");
    check(f.route != HeldRoute::Engine, "1: an unconfirmed timeout does not engine-flush");
}

// The two empty-queue timeouts in the verdict (generations 38 and 98) bump
// and do not flush. The next W is not in the queue.
static void testTimeoutWithEmptyQueue() {
    const uint64_t gen = 38;
    const uint64_t deadline = passwordPendingDeadlineOnAttemptStart(5000);
    const uint64_t now = deadline + 33;

    HeldKeyQueue q;
    PasswordTransition t = passwordAfterPendingTimeoutForAttempt(kStatePending, now, deadline, gen, gen);
    check(t.changesWord && t.nextState == kStateNormal && !t.markDirty && t.bumpGeneration,
          "2: timeout with an empty queue still clears PENDING and bumps the generation");
    HeldFlush f = q.poll(HeldResolution::NormalUnconfirmed, now);
    check(f.route == HeldRoute::None && f.keys.empty(), "2: timeout with an empty queue flushes nothing");
}

// Pass shape, generation 101: the not-password answer lands while PENDING,
// the generation is not bumped, and the held W engine-flushes.
static void testAnswerBeforeTimeout() {
    const uint64_t gen = 101;
    const uint64_t holdAt = 8000;
    const uint64_t deadline = passwordPendingDeadlineOnAttemptStart(holdAt);
    const uint64_t now = deadline - 1;

    HeldKeyQueue q;
    check(q.admit(down(W), P, false, true, holdAt) == HeldAdmit::Hold, "3: W down held");
    check(q.admit(up(W), P, false, true, holdAt + 20) == HeldAdmit::Hold, "3: W up held");

    PasswordTransition timeout = passwordAfterPendingTimeoutForAttempt(kStatePending, now, deadline, gen, gen);
    check(!timeout.changesWord && !timeout.bumpGeneration,
          "3: answer before timeout, the deadline has not passed");
    PasswordTransition answer = passwordAfterProbeResult(kStatePending, false, kSourceNone);
    check(answer.changesWord && answer.nextState == kStateNormal && !answer.markDirty && !answer.bumpGeneration,
          "3: not-password settles normal without bumping the generation");
    PasswordResolution res = passwordResolution(kStateNormal, gen, gen);
    check(res == PasswordResolution::NotPasswordAnswered,
          "3: the answer generation is the current generation");
    HeldFlush f = q.poll(heldOf(res), now);
    check(f.route == HeldRoute::Engine && f.keys.size() == 2, "3: answer before timeout engine-flushes the held W");
}

// r24: timeout bumps 124 to 125 and raw-flushes. The answer 94 ms later is
// for 124, so it is not NotPasswordAnswered, and the queue is already empty.
static void testAnswerAfterTimeout() {
    const uint64_t gen = 124;
    const uint64_t holdAt = 9000;
    const uint64_t deadline = passwordPendingDeadlineOnAttemptStart(holdAt);
    const uint64_t timeoutAt = deadline + 2;
    const uint64_t answerAt = timeoutAt + 94;

    HeldKeyQueue q;
    check(q.admit(down(W), P, false, true, holdAt) == HeldAdmit::Hold, "4: W down held");
    PasswordTransition t = passwordAfterPendingTimeoutForAttempt(kStatePending, timeoutAt, deadline, gen, gen);
    check(t.bumpGeneration && t.nextState == kStateNormal, "4: the timeout bumps before the answer");
    uint64_t genAfter = gen + 1;
    HeldFlush flushed = q.poll(HeldResolution::NormalUnconfirmed, timeoutAt);
    check(flushed.route == HeldRoute::Raw && flushed.keys.size() == 1,
          "4: answer after timeout, the held key already went raw");
    check(passwordResolution(kStateNormal, gen, genAfter) == PasswordResolution::NormalUnconfirmed,
          "4: an answer recorded for the pre-bump generation stays unconfirmed");
    check(passwordResolution(kStateNormal, ~uint64_t{0}, genAfter) == PasswordResolution::NormalUnconfirmed,
          "4: a dropped answer leaves no not-password generation");
    HeldFlush late = q.poll(HeldResolution::NormalUnconfirmed, answerAt);
    check(late.route == HeldRoute::None, "4: the late answer flushes nothing, the queue is empty");
}

// A probe that is still pending at kMaxHoldMs raw-flushes. The cap is
// measured from the first hold, and the route is raw.
static void testBackstopExpiry() {
    const uint64_t holdAt = 10000;
    HeldKeyQueue q;
    check(q.admit(down(W), P, false, true, holdAt) == HeldAdmit::Hold, "5: W down held while pending");
    check(q.poll(HeldResolution::Pending, holdAt + HeldKeyQueue::kMaxHoldMs - 1).route == HeldRoute::None,
          "5: backstop expiry, one millisecond early the key stays queued");
    HeldFlush f = q.poll(HeldResolution::Pending, holdAt + HeldKeyQueue::kMaxHoldMs);
    check(f.route == HeldRoute::Raw && f.keys.size() == 1,
          "5: backstop expiry at 250 ms raw-flushes while the probe is still pending");
    check(f.route != HeldRoute::Engine, "5: the backstop does not engine-flush");
}

int main() {
    testTimeoutWithHeldKeys();
    testTimeoutWithEmptyQueue();
    testAnswerBeforeTimeout();
    testAnswerAfterTimeout();
    testBackstopExpiry();
    std::printf("Residual1TimeoutFlushTests: %d/%d passed\n", total - failures, total);
    return failures ? 1 : 0;
}
