/*----------------------------------------------------------
EasyKey - Vietnamese input for Windows 11.
Copyright (C) 2026 Cino

SPDX-License-Identifier: GPL-3.0-only

The residual-1 timeout-to-flush decision (residual-1 verdict, branch
viktor/residual1-diag @14d0355). Characterized first against the old
behavior (timeout with held keys bumped and raw-flushed on that tick).
The contract below is the fix:

  1. timeout with keys still held: clear PENDING, do not bump, stay queued
  2. timeout with an empty queue: bump, flush nothing
  3. answer before the timeout: engine flush
  4. answer after the timeout, inside the retirement bound: engine flush,
     generation still the one the key was held under (not stale)
  5. backstop while still pending: raw at 250 ms from the first hold
  6. backstop while the answer is in flight (trial r14, hold age 266 ms):
     the generic 250 ms cap does not raw-flush; the answer engine-flushes.
     A probe that never answers raw-flushes at 250 ms after the timeout
     and the generation bumps then. Worst-case added latency is 310 ms
     (250 ms retirement plus at most 60 ms of replay ordering).
  7. a password answer, and an unconfirmed resolution with no answer in
     flight, raw-flush and never engine-flush

The stale-drop comparison is the generation mismatch passwordResolution
already applies. This file does not reimplement it.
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

// What the hook does before poll: one bump when the retirement bound has
// passed and the answer is still unconfirmed, then the resolution that
// poll consumes.
static HeldFlush pollLikeHook(HeldKeyQueue& q, int state, uint64_t resolvedGen, uint64_t& probeGen, uint64_t now) {
    PasswordResolution before = passwordResolution(state, resolvedGen, probeGen);
    if (q.takeRetirementBump(heldOf(before), now))
        probeGen += 1;
    return q.poll(heldOf(passwordResolution(state, resolvedGen, probeGen)), now);
}

// r14 shape: both W edges held under generation 75. The timeout fires 2 ms
// after the deadline. The generation stays, and the held W stays queued.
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

    PasswordTransition t = passwordAfterPendingTimeoutForAttempt(
        kStatePending, now, deadline, gen, gen, true);
    check(t.changesWord && t.nextState == kStateNormal && !t.markDirty, "1: timeout with held keys clears PENDING");
    check(!t.bumpGeneration && t.answerStillInFlight, "1: the generation bump waits while keys are held");
    q.armAnswerInFlight(now);
    check(q.answerInFlight() && q.answerRetireAt() == now + HeldKeyQueue::kAnswerRetirementMs,
          "1: the answer wait retires 250 ms after the timeout");
    uint64_t probeGen = gen;
    HeldFlush f = pollLikeHook(q, t.nextState, ~uint64_t{0}, probeGen, now);
    check(probeGen == gen, "1: the timeout tick does not bump");
    check(f.route == HeldRoute::None && q.size() == 2, "1: the held W stays queued on the timeout tick");
    check(f.route != HeldRoute::Engine, "1: an unconfirmed timeout does not engine-flush");
}

// The two empty-queue timeouts in the verdict (generations 38 and 98) bump
// and do not flush.
static void testTimeoutWithEmptyQueue() {
    const uint64_t gen = 38;
    const uint64_t deadline = passwordPendingDeadlineOnAttemptStart(5000);
    const uint64_t now = deadline + 33;

    HeldKeyQueue q;
    PasswordTransition t = passwordAfterPendingTimeoutForAttempt(
        kStatePending, now, deadline, gen, gen, false);
    check(t.changesWord && t.nextState == kStateNormal && !t.markDirty && t.bumpGeneration && !t.answerStillInFlight,
          "2: timeout with an empty queue still clears PENDING and bumps the generation");
    PasswordTransition heldDefault = passwordAfterPendingTimeoutForAttempt(kStatePending, now, deadline, gen, gen);
    check(heldDefault.bumpGeneration && !heldDefault.answerStillInFlight,
          "2: callers that do not pass a held queue stay on the bump path");
    uint64_t probeGen = gen + 1;
    check(passwordResolution(kStateNormal, gen, probeGen) == PasswordResolution::NormalUnconfirmed,
          "2: the stale-drop comparison still rejects an answer for the pre-bump generation");
    HeldFlush f = q.poll(HeldResolution::NormalUnconfirmed, now);
    check(f.route == HeldRoute::None && f.keys.empty(), "2: timeout with an empty queue flushes nothing");
}

// Pass shape, generation 101: the not-password answer lands while PENDING.
static void testAnswerBeforeTimeout() {
    const uint64_t gen = 101;
    const uint64_t holdAt = 8000;
    const uint64_t deadline = passwordPendingDeadlineOnAttemptStart(holdAt);
    const uint64_t now = deadline - 1;

    HeldKeyQueue q;
    check(q.admit(down(W), P, false, true, holdAt) == HeldAdmit::Hold, "3: W down held");
    check(q.admit(up(W), P, false, true, holdAt + 20) == HeldAdmit::Hold, "3: W up held");

    PasswordTransition timeout = passwordAfterPendingTimeoutForAttempt(
        kStatePending, now, deadline, gen, gen, true);
    check(!timeout.changesWord && !timeout.bumpGeneration && !timeout.answerStillInFlight,
          "3: answer before timeout, the deadline has not passed");
    PasswordTransition answer = passwordAfterProbeResult(kStatePending, false, kSourceNone);
    check(answer.changesWord && answer.nextState == kStateNormal && !answer.markDirty && !answer.bumpGeneration,
          "3: not-password settles normal without bumping the generation");
    check(passwordResolution(kStateNormal, gen, gen) == PasswordResolution::NotPasswordAnswered,
          "3: the answer generation is the current generation");
    HeldFlush f = q.poll(HeldResolution::NotPasswordAnswered, now);
    check(f.route == HeldRoute::Engine && f.keys.size() == 2, "3: answer before timeout engine-flushes the held W");
}

// r24 shape, after the fix: the timeout does not bump, the answer 94 ms
// later is for the same generation, and the NotPasswordAnswered arm
// engine-flushes. An answer for a generation that was bumped is still
// unconfirmed.
static void testAnswerAfterTimeout() {
    const uint64_t gen = 124;
    const uint64_t holdAt = 9000;
    const uint64_t deadline = passwordPendingDeadlineOnAttemptStart(holdAt);
    const uint64_t timeoutAt = deadline + 2;
    const uint64_t answerAt = timeoutAt + 94;

    HeldKeyQueue q;
    check(q.admit(down(W), P, false, true, holdAt) == HeldAdmit::Hold, "4: W down held");
    PasswordTransition t = passwordAfterPendingTimeoutForAttempt(
        kStatePending, timeoutAt, deadline, gen, gen, true);
    check(!t.bumpGeneration && t.answerStillInFlight && t.nextState == kStateNormal,
          "4: the timeout does not bump while the key is held");
    q.armAnswerInFlight(timeoutAt);
    uint64_t probeGen = gen;
    HeldFlush waiting = pollLikeHook(q, kStateNormal, ~uint64_t{0}, probeGen, timeoutAt);
    check(waiting.route == HeldRoute::None && probeGen == gen && q.size() == 1,
          "4: the held key stays queued at the timeout");
    check(answerAt < q.answerRetireAt(), "4: 94 ms after the timeout is inside the retirement bound");
    check(passwordResolution(kStateNormal, gen, probeGen) == PasswordResolution::NotPasswordAnswered,
          "4: the answer generation matches, so it is not stale");
    HeldFlush flushed = pollLikeHook(q, kStateNormal, gen, probeGen, answerAt);
    check(flushed.route == HeldRoute::Engine && flushed.keys.size() == 1 && probeGen == gen,
          "4: the late answer engine-flushes the held key and does not bump");
    check(passwordResolution(kStateNormal, gen, gen + 1) == PasswordResolution::NormalUnconfirmed,
          "4: the stale-drop comparison is unchanged once a generation has been bumped");
}

// A probe that is still pending at kMaxHoldMs raw-flushes. The worker never
// started, so there is no answer in flight to wait for.
static void testBackstopWhilePending() {
    const uint64_t holdAt = 10000;
    HeldKeyQueue q;
    check(q.admit(down(W), P, false, true, holdAt) == HeldAdmit::Hold, "5: W down held while pending");
    check(q.poll(HeldResolution::Pending, holdAt + HeldKeyQueue::kMaxHoldMs - 1).route == HeldRoute::None,
          "5: one millisecond early the key stays queued");
    HeldFlush f = q.poll(HeldResolution::Pending, holdAt + HeldKeyQueue::kMaxHoldMs);
    check(f.route == HeldRoute::Raw && f.keys.size() == 1,
          "5: at 250 ms from the first hold a still-pending probe raw-flushes");
    check(f.route != HeldRoute::Engine, "5: the pending backstop does not engine-flush");
}

// r14: hold age at the answer was 266 ms, past kMaxHoldMs, and the answer
// was 63 ms after the timeout. The generic cap must not raw-flush that key.
// A probe that never answers raw-flushes at timeout + 250 ms, and the
// generation bumps then.
static void testBackstopWhileAnswerInFlight() {
    check(HeldKeyQueue::kAnswerRetirementMs == 250, "6: the retirement bound is 250 ms");
    check(HeldKeyQueue::kAnswerRetirementMs + HeldKeyQueue::kInFlightTimeoutMs == 310,
          "6: worst-case added latency past the timeout is 310 ms");

    const uint64_t gen = 75;
    const uint64_t holdAt = 261014609;
    const uint64_t timeoutAt = 261014812;
    const uint64_t answerAt = 261014875; // 63 ms after the timeout, hold age 266 ms
    HeldKeyQueue q;
    check(q.admit(down(W), P, false, true, holdAt) == HeldAdmit::Hold, "6: W down held");
    check(q.admit(up(W), P, false, true, holdAt + 62) == HeldAdmit::Hold, "6: W up held");
    PasswordTransition t = passwordAfterPendingTimeoutForAttempt(
        kStatePending, timeoutAt, timeoutAt - 2, gen, gen, true);
    check(!t.bumpGeneration && t.answerStillInFlight, "6: r14 timeout defers the bump");
    q.armAnswerInFlight(timeoutAt);

    const uint64_t genericCap = holdAt + HeldKeyQueue::kMaxHoldMs;
    check(genericCap < answerAt, "6: the generic 250 ms cap falls before the r14 answer");
    uint64_t probeGen = gen;
    HeldFlush atCap = pollLikeHook(q, kStateNormal, ~uint64_t{0}, probeGen, genericCap);
    check(atCap.route == HeldRoute::None && probeGen == gen && q.size() == 2,
          "6: held-while-pending keys are exempt from the generic cap while the answer is in flight");

    HeldFlush answered = pollLikeHook(q, kStateNormal, gen, probeGen, answerAt);
    check(answered.route == HeldRoute::Engine && answered.keys.size() == 2 && probeGen == gen,
          "6: the late answer engine-flushes, drop stays 0 because the generation was not bumped");

    HeldKeyQueue never;
    never.admit(down(W), P, false, true, holdAt);
    never.armAnswerInFlight(timeoutAt);
    uint64_t retiredGen = gen;
    const uint64_t retireAt = timeoutAt + HeldKeyQueue::kAnswerRetirementMs;
    HeldFlush tooLate = pollLikeHook(never, kStateNormal, ~uint64_t{0}, retiredGen, retireAt);
    check(retiredGen == gen + 1, "6: a probe that never answers bumps the generation at the bound");
    check(tooLate.route == HeldRoute::Raw && tooLate.keys.size() == 1,
          "6: and raw-flushes the held key then");
    check(tooLate.route != HeldRoute::Engine, "6: retirement does not engine-flush");
    check(passwordResolution(kStateNormal, gen, retiredGen) == PasswordResolution::NormalUnconfirmed,
          "6: the answer that arrives after retirement is stale");
    check(!never.takeRetirementBump(HeldResolution::NormalUnconfirmed, retireAt + 1),
          "6: the retirement bump is one-shot");
}

// Password stays raw. An unconfirmed normal with no answer in flight stays
// raw. Neither path engine-flushes.
static void testPasswordAndUnconfirmedStayRaw() {
    {
        HeldKeyQueue q;
        q.admit(down(W), P, false, true, 0);
        q.armAnswerInFlight(60);
        check(!q.takeRetirementBump(HeldResolution::Password, 60 + 10),
              "7: a password answer does not retire-bump");
        HeldFlush f = q.poll(HeldResolution::Password, 60 + 10);
        check(f.route == HeldRoute::Raw && f.keys.size() == 1, "7: a password answer raw-flushes");
        check(f.route != HeldRoute::Engine, "7: a password answer does not engine-flush");
    }
    {
        HeldKeyQueue q;
        q.admit(down(W), P, false, true, 0);
        check(!q.answerInFlight(), "7: a dropped probe does not arm an answer wait");
        HeldFlush f = q.poll(HeldResolution::NormalUnconfirmed, 61);
        check(f.route == HeldRoute::Raw && f.route != HeldRoute::Engine,
              "7: unconfirmed with no answer in flight raw-flushes");
    }
    {
        HeldKeyQueue q;
        q.admit(down(W), P, false, true, 0);
        q.armAnswerInFlight(60);
        check(!q.takeRetirementBump(HeldResolution::NotPasswordAnswered, 60 + HeldKeyQueue::kAnswerRetirementMs),
              "7: a not-password answer at the bound does not bump");
        HeldFlush f = q.poll(HeldResolution::NotPasswordAnswered, 60 + HeldKeyQueue::kAnswerRetirementMs);
        check(f.route == HeldRoute::Engine, "7: the NotPasswordAnswered arm still engine-flushes at the bound");
    }
}

int main() {
    testTimeoutWithHeldKeys();
    testTimeoutWithEmptyQueue();
    testAnswerBeforeTimeout();
    testAnswerAfterTimeout();
    testBackstopWhilePending();
    testBackstopWhileAnswerInFlight();
    testPasswordAndUnconfirmedStayRaw();
    std::printf("Residual1TimeoutFlushTests: %d/%d passed\n", total - failures, total);
    return failures ? 1 : 0;
}
