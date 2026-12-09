//
//  TrayMenuModel.cpp
//  EasyKey
//  Copyright (C) 2026 Cino
//  SPDX-License-Identifier: GPL-3.0-only
//

#include "TrayMenuModel.h"

int trayTypingMode(bool language, bool mixedEnglish) {
    return language ? (mixedEnglish ? 2 : 1) : 0;
}

std::vector<TrayModeRow> trayModeRows(bool language, bool mixedEnglish,
                                      bool twoModesOnly, bool hasHotKey) {
    const int mode = trayTypingMode(language, mixedEnglish);
    if (twoModesOnly) {
        //no Mixed row exists here: the check follows vLanguage alone,
        //as updateData did before this model - a latent vMixedEnglish
        //flag does not create a third state in the two-modes menu
        return {
            {1, language, hasHotKey},
            {0, !language, false},
        };
    }
    return {
        {1, mode == 1, hasHotKey && !mixedEnglish},
        {2, mode == 2, hasHotKey && mixedEnglish},
        {0, mode == 0, false},
    };
}
