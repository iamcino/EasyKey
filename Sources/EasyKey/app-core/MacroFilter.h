//
//  MacroFilter.h
//  EasyKey
//  Copyright (C) 2026 Cino
//  SPDX-License-Identifier: GPL-3.0-only
//
//  Which shortcut rows the Shortcut list shows for a search query: a row
//  matches when the query appears in its shortcut or in its text, ignoring
//  case. An empty query matches every row, so clearing the search box
//  restores the full list. Pure logic, no Win32, so the filter can be
//  tested without the window.
//

#ifndef MacroFilter_h
#define MacroFilter_h

#include <string>
#include <utility>
#include <vector>

#ifndef _WIN32
#include <cwctype>
#endif

#ifdef _WIN32
#ifndef NOMINMAX
#define NOMINMAX
#endif
#ifndef WIN32_LEAN_AND_MEAN
#define WIN32_LEAN_AND_MEAN
#endif
#include <windows.h>
#endif

//Lowercase fold for matching: Windows Unicode folding when available (it
//covers Vietnamese letters the C locale leaves alone), towlower elsewhere.
inline std::wstring macroFilterFold(const std::wstring &text) {
    std::wstring folded = text;
#ifdef _WIN32
    if (!folded.empty())
        CharLowerBuffW(&folded[0], (DWORD)folded.size());
#else
    for (wchar_t &c : folded)
        c = (wchar_t)std::towlower(c);
#endif
    return folded;
}

inline bool macroRowMatches(const std::wstring &query, const std::pair<std::wstring, std::wstring> &row) {
    if (query.empty())
        return true;
    const std::wstring foldedQuery = macroFilterFold(query);
    return macroFilterFold(row.first).find(foldedQuery) != std::wstring::npos ||
           macroFilterFold(row.second).find(foldedQuery) != std::wstring::npos;
}

//Indexes into rows of the rows the query keeps, in row order; empty query keeps all.
inline std::vector<int> macroFilterVisible(const std::vector<std::pair<std::wstring, std::wstring>> &rows,
                                           const std::wstring &query) {
    std::vector<int> visible;
    for (int i = 0; i < (int)rows.size(); i++)
        if (macroRowMatches(query, rows[(size_t)i]))
            visible.push_back(i);
    return visible;
}

#endif /* MacroFilter_h */
