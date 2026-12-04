//
//  DefaultGames.h
//  EasyKey
//  Copyright (C) 2026 Cino
//  SPDX-License-Identifier: GPL-3.0-only
//
//  Which exe names are games for Game mode. The Win32 layer owns the
//  registry lists and passes them in. This header does no IO.
//
//  A saved name is a game, as before, including a saved copy of a built-in.
//  A built-in match exe is also a game unless that name is in the disabled
//  list. An empty disabled list means every built-in is on. The Win32 layer
//  removes a saved copy when the user switches that built-in off, so the
//  off state is the disabled list. LeagueClientUx.exe is the League lobby
//  and is not a built-in. TFTClient.exe is not the match process.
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
    if (exe.empty())
        return false;
    for (const std::string& item : userGames) {
        if (isSameExe(item, exe))
            return true;
    }
    if (!isDefaultGameExe(exe))
        return false;
    for (const std::string& off : disabledDefaults) {
        if (isSameExe(off, exe))
            return false;
    }
    return true;
}

#endif /* DefaultGames_h */
