/*----------------------------------------------------------
EasyKey - Vietnamese input for Windows 11.
Copyright (C) 2026 Cino

SPDX-License-Identifier: GPL-3.0-only

Hold-and-reinject for the Ctrl+T pending race (app-core/HeldKeyQueue,
design in debate/claude-omnibox5-design.md). While the password probe is
pending, plain typing keys are held. When it settles they are injected
again: through the engine only on a "not a password" answer for the current
focus, raw on password, an unconfirmed normal, or any doubt. A pending
timeout that left the answer in flight is covered by
Residual1TimeoutFlushTests. No held key is lost or
reordered:
 1. what is held and what passes;
 2. the flush decision per resolution kind;
 3. chords, clicks and overflow send the held keys raw first;
 4. order: keys typed while injected keys are on their way go after them;
 5. every held key has a way out (timer caps), so none is lost.
-----------------------------------------------------------*/
#include <cstdio>
#include "../app-core/HeldKeyQueue.h"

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
static const uint32_t A = 0x41, W = 0x57, D = 0x44, SHIFT = 0xA0, CTRL = 0xA2, RET = 0x0D;
static const HeldKeyKind P = HeldKeyKind::Printable, S = HeldKeyKind::Shift, O = HeldKeyKind::Other;

static bool sameKeys(const HeldFlush& f, const HeldKey* keys, size_t n) {
    if (f.keys.size() != n) return false;
    for (size_t i = 0; i < n; i++)
        if (f.keys[i].vkCode != keys[i].vkCode || f.keys[i].keyUp != keys[i].keyUp) return false;
    return true;
}

static void testWhatIsHeld() {
    HeldKeyQueue q;
    check(q.admit(down(A), P, false, false, 0) == HeldAdmit::Pass, "1: normal state, nothing held: a printable key passes");
    check(q.admit(down(SHIFT), S, false, true, 0) == HeldAdmit::Pass, "1: pending, empty queue: Shift down passes (it types nothing)");
    check(q.admit(down(A), P, true, true, 0) == HeldAdmit::Pass, "1: pending, Ctrl down: a chord key is never held");
    check(q.admit(down(RET), O, false, true, 0) == HeldAdmit::Pass, "1: pending, empty queue: Enter passes");
    check(q.admit(up(A), P, false, true, 0) == HeldAdmit::Pass, "1: pending, empty queue: a key-up whose down passed, passes");
    check(q.admit(down(A), P, false, true, 10) == HeldAdmit::Hold, "1: pending: the first plain printable key-down is held");
    check(q.admit(up(A), P, false, true, 12) == HeldAdmit::Hold, "1: its key-up is held after it");
    check(q.admit(up(SHIFT), S, false, true, 13) == HeldAdmit::Hold, "1: Shift up while keys are held is held (an upper-case A stays upper case)");
    check(q.size() == 3 && q.heldWhilePending() && q.wantsTimer(), "1: three events held, marked held-while-pending, timer wanted");
}

static void testFlushPerResolution() {
    {
        HeldKeyQueue q;
        q.admit(down(A), P, false, true, 0);
        q.admit(up(A), P, false, true, 5);
        check(q.poll(HeldResolution::Pending, 20).route == HeldRoute::None, "2: still pending: nothing goes out");
        HeldFlush f = q.poll(HeldResolution::NotPasswordAnswered, 30);
        HeldKey want[] = { down(A), up(A) };
        check(f.route == HeldRoute::Engine && sameKeys(f, want, 2), "2: not a password, answered for the current focus: through the engine, in order");
        check(q.empty() && q.inFlight() == 2, "2: queue empty, two keys in flight");
    }
    {
        HeldKeyQueue q;
        q.admit(down(A), P, false, true, 0);
        check(q.poll(HeldResolution::Password, 30).route == HeldRoute::Raw, "2: password: raw");
    }
    {
        HeldKeyQueue q;
        q.admit(down(A), P, false, true, 0);
        check(q.poll(HeldResolution::NormalUnconfirmed, 61).route == HeldRoute::Raw,
              "2: timeout, stale answer or dropped probe (normal without an answer): raw");
    }
    {
        HeldKeyQueue q;
        q.admit(down(A), P, false, true, 0);
        check(q.poll(HeldResolution::Pending, HeldKeyQueue::kMaxHoldMs).route == HeldRoute::Raw,
              "2: still pending at the hard cap (focus events kept restarting the probe): raw");
    }
}

static void testChordClickOverflow() {
    {
        HeldKeyQueue q;
        q.admit(down(A), P, false, true, 0);
        q.admit(up(A), P, false, true, 1);
        check(q.admit(down(CTRL), O, false, true, 2) == HeldAdmit::FlushThenInject, "3: Ctrl while keys are held: flush first");
        HeldFlush f = q.takeRawForChord(2);
        check(f.route == HeldRoute::Raw && f.keys.size() == 2, "3: the held keys go raw");
        check(q.inFlight() == 3, "3: the chord key itself is counted in flight behind them");
    }
    {
        HeldKeyQueue q;
        q.admit(down(A), P, false, true, 0);
        check(q.admit(down(RET), O, false, true, 2) == HeldAdmit::FlushThenInject, "3: Enter while keys are held: flush first");
    }
    {
        HeldKeyQueue q;
        q.admit(down(A), P, false, true, 0);
        HeldFlush f = q.takeRawForClick(3);
        check(f.route == HeldRoute::Raw && f.keys.size() == 1 && q.empty(), "3: a click: held keys raw");
        check(q.takeRawForClick(4).route == HeldRoute::None, "3: a click with nothing held: nothing");
    }
    {
        HeldKeyQueue q;
        for (size_t i = 0; i < HeldKeyQueue::kMaxHeld; i++)
            q.admit(i % 2 ? up(A) : down(A), P, false, true, i);
        check(q.size() == HeldKeyQueue::kMaxHeld, "3: the queue fills to its cap");
        check(q.admit(down(W), P, false, true, 20) == HeldAdmit::FlushThenInject, "3: overflow: flush raw first, the new key after them");
    }
}

static void testOrder() {
    HeldKeyQueue q;
    q.admit(down(W), P, false, true, 0);
    q.poll(HeldResolution::NotPasswordAnswered, 30); //w down in flight
    check(q.admit(up(W), P, false, false, 31) == HeldAdmit::Hold, "4: a key typed while replays are in flight is held, even when normal");
    check(q.admit(down(D), P, false, false, 31) == HeldAdmit::Hold, "4: and the next key-down too");
    check(!q.heldWhilePending(), "4: those were not held while pending");
    check(q.poll(HeldResolution::NotPasswordAnswered, 32).route == HeldRoute::None, "4: they wait while the replay is in flight");
    q.onReplayReturned();
    HeldFlush f = q.poll(HeldResolution::NormalUnconfirmed, 33);
    HeldKey want[] = { up(W), down(D) };
    check(f.route == HeldRoute::Engine && sameKeys(f, want, 2), "4: replay back: they go out next, through the engine (field already normal)");
    q.onReplayReturned();
    q.onReplayReturned();
    check(q.inFlight() == 0 && !q.wantsTimer(), "4: all back: nothing in flight, no timer");
    check(q.admit(down(A), P, false, false, 40) == HeldAdmit::Pass, "4: idle and normal again: keys pass");

    HeldKeyQueue q2;
    q2.admit(down(W), P, false, true, 0);
    q2.poll(HeldResolution::NotPasswordAnswered, 30);
    q2.admit(down(A), P, false, false, 31);
    check(q2.poll(HeldResolution::Password, 32).route == HeldRoute::None, "4: password while a replay is in flight: wait for it");
    q2.onReplayReturned();
    check(q2.poll(HeldResolution::Password, 34).route == HeldRoute::Raw, "4: then the keys typed meanwhile go raw");
}

static void testNoKeyLost() {
    HeldKeyQueue q;
    q.admit(down(W), P, false, true, 0);
    q.poll(HeldResolution::NotPasswordAnswered, 10);
    q.admit(down(A), P, false, false, 11);
    //the injected key never comes back (another hook ate it, UIPI)
    check(q.poll(HeldResolution::NotPasswordAnswered, 10 + HeldKeyQueue::kInFlightTimeoutMs).route == HeldRoute::None,
          "5: in-flight timeout not reached yet: wait");
    HeldFlush f = q.poll(HeldResolution::NotPasswordAnswered, 11 + HeldKeyQueue::kInFlightTimeoutMs);
    check(f.route == HeldRoute::Engine && f.keys.size() == 1 && q.inFlight() == 1,
          "5: past the in-flight timeout the held key still goes out");
    q.onReplayReturned();
    q.onReplayReturned(); //a stray extra return
    check(q.inFlight() == 0, "5: the in-flight count never underflows");

    HeldKeyQueue q2;
    q2.admit(down(A), P, false, true, 100);
    HeldFlush g = q2.poll(HeldResolution::Pending, 100 + HeldKeyQueue::kMaxHoldMs);
    check(g.route == HeldRoute::Raw && g.keys.size() == 1 && q2.empty(),
          "5: a probe that never answers: the hard cap sends the key raw");
}

static void testShortSendRequeue() {
    //6. a SendInput short-send: the unsent tail goes back once, then raw
    HeldKeyQueue q;
    q.admit(down(W), P, false, true, 0);
    q.admit(down(A), P, false, true, 1);
    HeldFlush f = q.poll(HeldResolution::NotPasswordAnswered, 10);
    check(f.route == HeldRoute::Engine && f.keys.size() == 2 && q.inFlight() == 2,
          "6: both keys flush through the engine");
    //SendInput sent only the first; the tail is requeued
    std::vector<HeldKey> tail(f.keys.begin() + 1, f.keys.end());
    check(q.requeueUnsent(tail, 11), "6: the unsent tail is taken back once");
    check(q.size() == 1 && q.inFlight() == 1, "6: the tail is held again and no longer in flight");
    q.onReplayReturned();
    HeldFlush g = q.poll(HeldResolution::NotPasswordAnswered, 12);
    check(g.route == HeldRoute::Raw && g.keys.size() == 1 && g.keys[0].vkCode == A,
          "6: a requeued key goes raw next, never through the engine again");
    check(!q.requeueUnsent(g.keys, 13), "6: a second short-send is not requeued again");
    check(q.empty(), "6: the dropped tail stays dropped");

    //a fresh batch after the drop requeues normally
    q.onReplayReturned();
    q.admit(down(W), P, false, true, 100);
    HeldFlush h = q.poll(HeldResolution::NotPasswordAnswered, 110);
    check(h.route == HeldRoute::Engine && q.requeueUnsent(h.keys, 111),
          "6: the next batch may requeue once again");
}

int main() {
    testWhatIsHeld();
    testFlushPerResolution();
    testChordClickOverflow();
    testOrder();
    testNoKeyLost();
    testShortSendRequeue();
    std::printf("HeldKeyQueueTests: %d/%d passed\n", total - failures, total);
    return failures ? 1 : 0;
}
