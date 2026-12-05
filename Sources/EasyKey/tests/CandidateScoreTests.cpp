//
//  CandidateScoreTests.cpp
//  EasyKey
//  Copyright (C) 2026 Cino
//  SPDX-License-Identifier: GPL-3.0-only
//
//  The tray candidate ranking (audit item A10-6): the +5 tiebreak goes to a
//  known game - built-in or saved - so a game the user already runs surfaces
//  first; unknown fullscreen apps rank on foreground and fullscreen alone.
//

#include <cstdio>

#include "CandidateScore.h"

static int failures = 0;
static int total = 0;
static void check(bool cond, const char* label) {
    ++total;
    if (!cond) {
        ++failures;
        std::printf("FAIL [%s]\n", label);
    }
}

int main() {
    //1. the weights, one at a time
    check(candidateScore(false, false, false, false) == 0, "1: plain window scores 0");
    check(candidateScore(true, false, false, false) == 100, "1: last foreground +100");
    check(candidateScore(false, true, false, false) == 30, "1: fullscreen +30");
    check(candidateScore(false, false, true, false) == 5, "1: known game +5");
    check(candidateScore(false, false, false, true) == -50, "1: privilege-locked -50");

    //2. the A10-6 direction: at equal foreground/fullscreen, a known game
    //outranks an unknown app, and an unknown app gets no bonus
    check(candidateScore(true, true, true, false) > candidateScore(true, true, false, false),
          "2: known game beats unknown at equal weights");
    check(candidateScore(false, true, false, false) == 30, "2: unknown fullscreen app gets no +5");
    check(candidateScore(true, false, true, false) == 105, "2: foreground known game is 105");

    //3. the +5 only breaks near-ties: it never outweighs foreground or fullscreen
    check(candidateScore(false, false, true, false) < candidateScore(false, true, false, false),
          "3: +5 does not outweigh fullscreen");
    check(candidateScore(false, true, true, false) < candidateScore(true, false, false, false),
          "3: fullscreen+5 does not outweigh foreground");

    //4. locked stays last even for a known fullscreen game
    check(candidateScore(true, true, true, true) == 85, "4: locked known game keeps its weights minus 50");
    check(candidateScore(false, false, false, true) < candidateScore(false, false, false, false),
          "4: locked plain window is below an unlocked one");

    std::printf("CandidateScoreTests: %d/%d passed\n", total - failures, total);
    return failures ? 1 : 0;
}
