/*----------------------------------------------------------
EasyKey - Vietnamese input for Windows 11.
Copyright (C) 2026 Cino

SPDX-License-Identifier: GPL-3.0-only

Enter in an EasyKey text box (issue #196): Enter that confirms an IME
composition commits the text and does not add or save a shortcut; a held
Enter runs the action once.
-----------------------------------------------------------*/
#include <cstdio>
#include "../app-core/EditEnter.h"

static int total = 0, failures = 0;
static void check(bool ok, const char* label) {
    ++total;
    if (!ok) {
        ++failures;
        std::printf("FAIL [%s]\n", label);
    }
}

int main() {
    check(editEnterAction(false, false) == EditEnterAction::Activate, "plain Enter runs the action");
    check(editEnterAction(false, true) == EditEnterAction::ToIme, "Enter while composing goes to the IME");
    check(editEnterAction(true, true) == EditEnterAction::ToIme, "held Enter while composing goes to the IME");
    check(editEnterAction(true, false) == EditEnterAction::Ignore, "a repeat of a held Enter does nothing");

    //one press, then the key repeats while held: exactly one action
    int actions = 0;
    bool repeats[] = { false, true, true, true };
    for (bool r : repeats)
        if (editEnterAction(r, false) == EditEnterAction::Activate)
            actions++;
    check(actions == 1, "held Enter adds or saves once");

    //Enter commits a candidate, then a fresh Enter: one action, from the second press only
    actions = 0;
    if (editEnterAction(false, true) == EditEnterAction::Activate) actions++;
    if (editEnterAction(false, false) == EditEnterAction::Activate) actions++;
    check(actions == 1, "commit Enter then fresh Enter: one action");

    std::printf("%d/%d edit Enter tests passed\n", total - failures, total);
    return failures == 0 ? 0 : 1;
}
