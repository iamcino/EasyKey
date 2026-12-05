/*----------------------------------------------------------
EasyKey - Vietnamese input for Windows 11.
Copyright (C) 2026 Cino

SPDX-License-Identifier: GPL-3.0-only OR MIT

This file was written for EasyKey and holds no OpenKey code.
Inside EasyKey it is used under the GNU GPL version 3, like
the rest of the program. On its own you may also use it under
the MIT license, see LICENSES/MIT.txt.
-----------------------------------------------------------*/
#pragma once

#include <cstddef>

// True when token appears as a whole argument in a Windows command line.
// Arguments split on spaces outside quotes; surrounding quotes are not part
// of the argument. A substring search would also match the token inside a
// longer argument or inside the quoted exe path.
inline bool commandLineHasToken(const wchar_t* commandLine, const wchar_t* token) {
    if (!commandLine || !token || !*token)
        return false;
    size_t tokenLength = 0;
    while (token[tokenLength])
        tokenLength++;
    const wchar_t* p = commandLine;
    while (*p) {
        while (*p == L' ' || *p == L'\t')
            p++;
        if (!*p)
            break;
        const wchar_t* start = p;
        bool quoted = false;
        size_t length = 0;
        bool same = true;
        while (*p && (quoted || (*p != L' ' && *p != L'\t'))) {
            if (*p == L'"') {
                quoted = !quoted;
                p++;
                continue;
            }
            if (length < tokenLength && *p != token[length])
                same = false;
            length++;
            p++;
        }
        (void)start;
        if (same && length == tokenLength)
            return true;
    }
    return false;
}
