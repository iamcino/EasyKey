//
//  CandidateScore.h
//  EasyKey
//  Copyright (C) 2026 Cino
//  SPDX-License-Identifier: GPL-3.0-only
//
//  How the tray ranks running windows as game candidates. Pure weights, no
//  Win32 calls, so the tests can exercise them; the finder supplies the
//  facts (foreground, fullscreen, known game, privilege lock).
//
//  The last real foreground window dominates (+100): the game the user just
//  left is the one they mean. Fullscreen adds +30. A known game - built-in
//  or saved - gets a +5 tiebreak so it surfaces ahead of an unknown app at
//  equal weight (audit item A10-6, owner decision 2026-12-05). A window the
//  hook cannot reach because it runs elevated loses 50 and sinks.
//

#ifndef CandidateScore_h
#define CandidateScore_h

inline int candidateScore(bool lastForeground, bool fullscreen, bool knownGame, bool locked) {
    int score = 0;
    if (lastForeground)
        score += 100;
    if (fullscreen)
        score += 30;
    if (knownGame)
        score += 5;
    if (locked)
        score -= 50;
    return score;
}

#endif /* CandidateScore_h */
