//
//  HeldKeyQueue.cpp
//  EasyKey
//  Copyright (C) 2026 Cino
//  SPDX-License-Identifier: GPL-3.0-only
//

#include "HeldKeyQueue.h"

#include <utility>

HeldAdmit HeldKeyQueue::admit(const HeldKey& key, HeldKeyKind kind, bool chordDown, bool pending, uint64_t now) {
    bool busy = !held_.empty() || inFlight_ > 0;
    if (kind == HeldKeyKind::Other || (chordDown && !key.keyUp)) {
        //a chord, Enter, Tab, a modifier...: never held. If keys are held or
        //still on their way, it goes out behind them
        return busy ? HeldAdmit::FlushThenInject : HeldAdmit::Pass;
    }
    if (key.keyUp || kind == HeldKeyKind::Shift) {
        //a key-up (or Shift down) only joins a queue that is already there:
        //its key-down was either held, or passed before holding began
        if (!busy)
            return HeldAdmit::Pass;
    } else if (!busy && !pending) {
        return HeldAdmit::Pass;
    }
    if (held_.size() >= kMaxHeld)
        return HeldAdmit::FlushThenInject;
    if (held_.empty()) {
        firstHoldTick_ = now;
        if (inFlight_ == 0)
            requeued_ = false; //a fresh burst may requeue once again
    }
    if (pending)
        heldWhilePending_ = true;
    held_.push_back(key);
    return HeldAdmit::Hold;
}

HeldFlush HeldKeyQueue::take(HeldRoute route, uint64_t now) {
    HeldFlush flush;
    flush.route = route;
    flush.keys = std::move(held_);
    held_.clear();
    inFlight_ += flush.keys.size();
    if (!flush.keys.empty())
        lastInjectTick_ = now;
    heldWhilePending_ = false;
    answerInFlight_ = false;
    answerRetireAt_ = 0;
    firstHoldTick_ = 0;
    return flush;
}

HeldFlush HeldKeyQueue::takeRawForChord(uint64_t now) {
    HeldFlush flush = take(HeldRoute::Raw, now);
    inFlight_ += 1; //the event that caused it, injected right after these
    lastInjectTick_ = now;
    return flush;
}

HeldFlush HeldKeyQueue::takeRawForClick(uint64_t now) {
    if (held_.empty())
        return HeldFlush();
    return take(HeldRoute::Raw, now);
}

void HeldKeyQueue::armAnswerInFlight(uint64_t now) {
    if (held_.empty() || !heldWhilePending_)
        return;
    answerInFlight_ = true;
    answerRetireAt_ = now + kAnswerRetirementMs;
}

bool HeldKeyQueue::takeRetirementBump(HeldResolution resolution, uint64_t now) {
    if (!answerInFlight_ || held_.empty())
        return false;
    if (resolution != HeldResolution::NormalUnconfirmed || now < answerRetireAt_)
        return false;
    //the caller bumps once. poll then raw-flushes, including when a replay
    //is still in flight and the flush itself waits out kInFlightTimeoutMs
    answerInFlight_ = false;
    return true;
}

HeldFlush HeldKeyQueue::poll(HeldResolution resolution, uint64_t now) {
    if (inFlight_ > 0) {
        if (now - lastInjectTick_ <= kInFlightTimeoutMs)
            return HeldFlush(); //earlier keys are still on their way: these go after them
        inFlight_ = 0;          //taken as gone; nothing more to wait for
    }
    if (held_.empty()) {
        answerInFlight_ = false;
        return HeldFlush();
    }
    if (answerInFlight_) {
        //exempt from the generic kMaxHoldMs cap while this generation's
        //answer can still be applied. Password stays raw. Unconfirmed stays
        //queued until the retirement bound, then raw. Never the engine.
        if (resolution == HeldResolution::NotPasswordAnswered)
            return take(requeued_ ? HeldRoute::Raw : HeldRoute::Engine, now);
        if (resolution == HeldResolution::Password)
            return take(HeldRoute::Raw, now);
        if (resolution == HeldResolution::NormalUnconfirmed) {
            if (now >= answerRetireAt_)
                return take(HeldRoute::Raw, now);
            return HeldFlush();
        }
        //a newer probe is pending: that bump retired this wait
        answerInFlight_ = false;
    }
    if (now - firstHoldTick_ >= kMaxHoldMs)
        return take(HeldRoute::Raw, now);
    switch (resolution) {
    case HeldResolution::Pending:
        return HeldFlush();
    case HeldResolution::Password:
        return take(HeldRoute::Raw, now);
    case HeldResolution::NotPasswordAnswered:
        return take(requeued_ ? HeldRoute::Raw : HeldRoute::Engine, now);
    case HeldResolution::NormalUnconfirmed:
    default:
        //keys held only to stay behind injected ones were typed into a field
        //already known normal; keys held while pending need an answer
        return take(heldWhilePending_ ? HeldRoute::Raw : HeldRoute::Engine, now);
    }
}

bool HeldKeyQueue::requeueUnsent(const std::vector<HeldKey>& keys, uint64_t now) {
    if (keys.empty() || requeued_)
        return false;
    inFlight_ = inFlight_ >= keys.size() ? inFlight_ - keys.size() : 0;
    held_.insert(held_.begin(), keys.begin(), keys.end());
    firstHoldTick_ = now;
    heldWhilePending_ = true;
    answerInFlight_ = false;
    answerRetireAt_ = 0;
    requeued_ = true;
    return true;
}

void HeldKeyQueue::onReplayReturned() {
    if (inFlight_ > 0)
        --inFlight_;
}
