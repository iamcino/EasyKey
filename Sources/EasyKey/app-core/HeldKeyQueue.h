//
//  HeldKeyQueue.h
//  EasyKey
//  Copyright (C) 2026 Cino
//  SPDX-License-Identifier: GPL-3.0-only
//
//  Hold-and-reinject for the Ctrl+T pending race (design:
//  debate/claude-omnibox5-design.md). While the password probe is pending,
//  the hook cannot tell which field a key goes into, because Chromium's focus
//  events trail its real focus. So the hook swallows plain typing keys and
//  keeps them here. When the probe settles, the keys are injected again, and
//  they land in the field that has focus at that moment, which is the field
//  the probe just checked:
//    - "not a password" answered for the current focus: through the engine;
//    - password, a retired wait, or any unconfirmed normal: raw, past the engine.
//  A pending timeout while printable keys are still held does not raw-flush
//  them and does not bump the probe generation. They stay queued until that
//  generation's answer is applied (the NotPasswordAnswered arm above) or until
//  kAnswerRetirementMs after the timeout. The generic 250 ms cap still
//  raw-flushes a probe that is still pending, and it does not apply to keys
//  whose answer is in flight: trial r14 was already 266 ms old when the
//  answer arrived, 63 ms after the timeout. Worst-case added latency past
//  the 60 ms timeout is kAnswerRetirementMs plus at most kInFlightTimeoutMs
//  of replay ordering, 310 ms. A probe that never answers still raw-flushes
//  by that bound, and the generation bumps then so the late answer is stale.
//  A key held for a password probe never engine-flushes on an unconfirmed
//  resolution. The password-answered path is unchanged.
//  Anything else typed while keys are held (a chord, Enter, Tab, overflow)
//  sends the held keys raw first and goes after them itself.
//
//  Ordering: injected keys go to the back of the system input queue. A key
//  the user typed meanwhile may already be ahead of them, so until every
//  injected key has come back through the hook ("in flight"), new keys are
//  held too and go out after them.
//
//  Pure: no Windows headers. The hook thread owns the only instance; nothing
//  here is thread-safe, and nothing needs to be.
//

#ifndef HeldKeyQueue_h
#define HeldKeyQueue_h

#include <cstddef>
#include <cstdint>
#include <vector>

//one keyboard event as the hook saw it; the hook rebuilds an INPUT from it
struct HeldKey {
    uint32_t vkCode = 0;
    uint32_t scanCode = 0;
    uint32_t flags = 0;  //KBDLLHOOKSTRUCT flags as seen (extended bit used on re-injection)
    bool keyUp = false;
};

//how the hook classifies an event before asking the queue
enum class HeldKeyKind {
    Printable,  //a printable content key (letters, digits, punctuation, space)
    Shift,      //Shift, left or right: part of plain typing, held so case survives
    Other       //anything else: Ctrl, Alt, Win, Enter, Tab, arrows, Backspace, Caps Lock...
};

enum class HeldAdmit {
    Pass,            //not ours: the hook carries on as before
    Hold,            //swallow it; it is in the queue now
    FlushThenInject  //swallow it; inject the held keys raw (takeRawForChord) and
                     //then this event with the replay marker, so it stays behind them
};

//what the password state says when the hook polls the queue
enum class HeldResolution {
    Pending,              //a probe is still pending for the current focus
    Password,             //the current focus is a password field
    NotPasswordAnswered,  //the probe for the current focus (current generation) said "not a password"
    NormalUnconfirmed     //normal, but not by an answer: timeout, a stale answer, a dropped probe
};

enum class HeldRoute {
    None,    //nothing to send now
    Engine,  //inject with the replay-engine marker: the hook runs them through the engine
    Raw      //inject with the replay-raw marker: the hook passes them untouched
};

struct HeldFlush {
    HeldRoute route = HeldRoute::None;
    std::vector<HeldKey> keys;
};

class HeldKeyQueue {
public:
    //16 events = 8 key-down/up pairs: well above what one types in the 60 ms
    //window (a fast typist makes 1-2 keys there), small enough that an
    //overflow flush stays one SendInput call
    static constexpr size_t kMaxHeld = 16;
    //injected keys normally come back through the hook in well under 1 ms;
    //after this long they are taken as gone (another hook ate them, UIPI)
    static constexpr uint64_t kInFlightTimeoutMs = 60;
    //a hard cap from the first held key: however many focus events restart
    //the probe, held keys go out raw after this. Keys whose probe answer is
    //still in flight are exempt until kAnswerRetirementMs after the timeout.
    static constexpr uint64_t kMaxHoldMs = 250;
    //measured from the pending timeout that left the generation unbumped,
    //not from the first hold. 250 ms. Added to the 60 ms timeout, the
    //never-answers raw flush is at most this plus kInFlightTimeoutMs (310 ms
    //after the timeout) when a replay is still on its way.
    static constexpr uint64_t kAnswerRetirementMs = kMaxHoldMs;

    //a physical (or foreign-injected) keyboard event, after the hook has
    //applied the pending timeout. pending = the state word is PW_PENDING now;
    //chordDown = Ctrl, Alt or Win is down
    HeldAdmit admit(const HeldKey& key, HeldKeyKind kind, bool chordDown, bool pending, uint64_t now);

    //after FlushThenInject: the held keys, to be injected raw before the event
    //that caused it. Counts them, plus the event the caller injects after
    //them, as in flight
    HeldFlush takeRawForChord(uint64_t now);

    //a mouse button went down: held keys go raw now (the click itself cannot
    //be held, so it passes; see the design note on clicks)
    HeldFlush takeRawForClick(uint64_t now);

    //the timer, the probe's wake-up message and every hook event call this:
    //decides whether the held keys can go out now, and which way
    HeldFlush poll(HeldResolution resolution, uint64_t now);

    //the pending timeout cleared PENDING and did not bump, because these
    //keys are held for that generation. The wait retires at
    //now + kAnswerRetirementMs
    void armAnswerInFlight(uint64_t now);

    //true when that wait's bound has passed and the resolution is still
    //unconfirmed. The caller bumps the probe generation once, then polls:
    //the late answer is stale and the keys go raw. Password and
    //not-password answers are the decision, so this stays false for them.
    //One-shot: a second call does not ask for another bump.
    bool takeRetirementBump(HeldResolution resolution, uint64_t now);

    bool answerInFlight() const { return answerInFlight_; }
    uint64_t answerRetireAt() const { return answerRetireAt_; }

    //a SendInput short-send left these keys unsent: take them back at the
    //head of the queue, once. They stop counting as in flight, and the next
    //poll sends them raw - a key the system refused once does not go through
    //the engine again. Returns false when this batch already requeued once;
    //the caller then drops the tail and resyncs the session (A2-1)
    bool requeueUnsent(const std::vector<HeldKey>& keys, uint64_t now);

    //one of our replayed keys came back through the hook
    void onReplayReturned();

    bool empty() const { return held_.empty(); }
    size_t size() const { return held_.size(); }
    size_t inFlight() const { return inFlight_; }
    //the hook keeps its polling timer alive while this is true
    bool wantsTimer() const { return !held_.empty() || inFlight_ > 0; }
    //some held key was swallowed while the probe was pending, so only an
    //answer for the current focus may send the batch through the engine
    bool heldWhilePending() const { return heldWhilePending_; }

private:
    HeldFlush take(HeldRoute route, uint64_t now);

    std::vector<HeldKey> held_;
    size_t inFlight_ = 0;
    uint64_t firstHoldTick_ = 0;
    uint64_t lastInjectTick_ = 0;
    bool heldWhilePending_ = false;
    bool answerInFlight_ = false;
    uint64_t answerRetireAt_ = 0;
    bool requeued_ = false;
};

#endif /* HeldKeyQueue_h */
