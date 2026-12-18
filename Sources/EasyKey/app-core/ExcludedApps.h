//
//  ExcludedApps.h
//  EasyKey
//  Copyright (C) 2026 Cino
//  SPDX-License-Identifier: GPL-3.0-only
//
//  Apps where EasyKey must stay raw: credential surfaces whose fields a
//  custom control may not expose as password to UIA/MSAA. The built-in
//  list is small and named on purpose; it is not a per-app shim table and
//  does not grow by report. The user mechanism mirrors DefaultGames: the
//  Win32 layer owns the registry lists and passes them in, a saved name is
//  excluded, and a built-in can be switched off into the disabled list.
//  This header does no IO.
//

#ifndef ExcludedApps_h
#define ExcludedApps_h

#include "ExeName.h"
#include <string>
#include <vector>

inline const char* defaultExcludedExe(int index) {
    static const char* const names[] = {
        "KeePass.exe",
        "KeePassXC.exe",
        "Bitwarden.exe",
        "1Password.exe",
    };
    return names[index];
}

inline int defaultExcludedExeCount() {
    return 4;
}

inline const char* defaultExcludedCanonicalName(const std::string& exe) {
    for (int i = 0; i < defaultExcludedExeCount(); ++i) {
        if (isSameExe(defaultExcludedExe(i), exe))
            return defaultExcludedExe(i);
    }
    return 0;
}

inline bool isDefaultExcludedExe(const std::string& exe) {
    return defaultExcludedCanonicalName(exe) != 0;
}

// userExcluded: saved exe names the user added. disabledDefaults: built-in
// names the user switched off. A saved copy of a built-in is excluded even
// if the built-in was switched off, same rule as DefaultGames.
inline bool isExcludedApp(const std::string& exe,
                          const std::vector<std::string>& userExcluded,
                          const std::vector<std::string>& disabledDefaults) {
    if (exe.empty())
        return false;
    for (const std::string& item : userExcluded) {
        if (isSameExe(item, exe))
            return true;
    }
    if (!isDefaultExcludedExe(exe))
        return false;
    for (const std::string& off : disabledDefaults) {
        if (isSameExe(off, exe))
            return false;
    }
    return true;
}

#endif /* ExcludedApps_h */
