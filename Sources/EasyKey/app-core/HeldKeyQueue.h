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
//    - password, timeout, or any doubt: raw, past the engine.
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
    //the probe, held keys go out raw after this
    static constexpr uint64_t kMaxHoldMs = 250;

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
};

#endif /* HeldKeyQueue_h */
