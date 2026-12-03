//
//  DefaultGames.h
//  EasyKey
//  Copyright (C) 2026 Cino
//  SPDX-License-Identifier: GPL-3.0-only
//
//  Which exe names are games for Game mode. The Win32 layer owns the
//  registry lists and passes them in. This header does no IO.
//
//  The two built-in match executables are named here. The decision still
//  follows the saved user list only, which is what the Win32 check does
//  today: a name not in that list is not a game. The disabled-defaults
//  list is accepted so the characterization tests can call the shape the
//  Win32 layer will use, and it is not consulted yet.
//

#ifndef DefaultGames_h
#define DefaultGames_h

#include "ExeName.h"
#include <string>
#include <vector>

// Match windows. LeagueClientUx.exe is the League lobby and stays a typing
// surface. TFTClient.exe is not the match; the shipping process is.
inline const char* defaultGameExe(int index) {
    static const char* const names[] = {
        "TFTClient-Win64-Shipping.exe",
        "League of Legends.exe",
    };
    return names[index];
}

inline int defaultGameExeCount() {
    return 2;
}

inline const char* defaultGameCanonicalName(const std::string& exe) {
    for (int i = 0; i < defaultGameExeCount(); ++i) {
        if (isSameExe(defaultGameExe(i), exe))
            return defaultGameExe(i);
    }
    return 0;
}

inline bool isDefaultGameExe(const std::string& exe) {
    return defaultGameCanonicalName(exe) != 0;
}

// userGames: saved exe names. disabledDefaults: built-in names the user
// switched off. An empty disabled list means nothing has been switched off.
inline bool isGameApp(const std::string& exe,
                      const std::vector<std::string>& userGames,
                      const std::vector<std::string>& disabledDefaults) {
    (void)disabledDefaults;
    if (exe.empty())
        return false;
    for (const std::string& item : userGames) {
        if (isSameExe(item, exe))
            return true;
    }
    return false;
}

#endif /* DefaultGames_h */
