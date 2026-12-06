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

#include <string>
#include <string_view>

// Replaces every occurrence of the literal token "{version}" in text with
// version. Any other "{...}" token is left untouched (typo guard is the
// checker's job at build time; runtime never invents a substitution).
// An empty version removes the token from the result.
inline std::wstring expandVersionToken(std::wstring_view text, std::wstring_view version) {
    std::wstring result;
    result.reserve(text.size());
    const std::wstring_view token = L"{version}";
    size_t i = 0;
    while (i < text.size()) {
        if (i + token.size() <= text.size() && text.substr(i, token.size()) == token) {
            result.append(version);
            i += token.size();
        } else {
            result.push_back(text[i]);
            ++i;
        }
    }
    return result;
}
