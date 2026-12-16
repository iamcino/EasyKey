/*----------------------------------------------------------
EasyKey - Vietnamese input for Windows 11.
Copyright (C) 2026 Cino

SPDX-License-Identifier: GPL-3.0-only

Shortcut list search filter: typing filters rows live on the shortcut
and on its text, case-insensitively; clearing the box restores the
full list.
-----------------------------------------------------------*/
#include <cstdio>
#include "../app-core/MacroFilter.h"

static int total = 0, failures = 0;
static void check(bool ok, const char* label) {
    ++total;
    if (!ok) {
        ++failures;
        std::printf("FAIL [%s]\n", label);
    }
}

static bool same(const std::vector<int>& got, const std::vector<int>& want) {
    return got == want;
}

int main() {
    const std::vector<std::pair<std::wstring, std::wstring>> rows = {
        { L"vn", L"Việt Nam" },
        { L"ko", L"không" },
        { L"dc", L"được" },
        { L"hn", L"Hà Nội" },
        { L"OK", L"đồng ý" },
    };

    check(same(macroFilterVisible(rows, L""), { 0, 1, 2, 3, 4 }), "empty query keeps every row");
    check(same(macroFilterVisible(rows, L"vn"), { 0 }), "shortcut text match");
    check(same(macroFilterVisible(rows, L"VN"), { 0 }), "query case does not matter");
    check(same(macroFilterVisible(rows, L"việt"), { 0 }), "expansion text match");
#ifdef _WIN32
    //The Windows fold covers Vietnamese capitals; the C locale fold on other
    //platforms leaves them, so this cell only runs where the fold is full.
    check(same(macroFilterVisible(rows, L"VIỆT"), { 0 }), "expansion match ignores case");
#endif
    check(same(macroFilterVisible(rows, L"không"), { 1 }), "expansion of another row");
    check(same(macroFilterVisible(rows, L"đượ"), { 2 }), "partial expansion match");
    check(same(macroFilterVisible(rows, L"ok"), { 4 }), "lowercase query finds uppercase shortcut");
    check(same(macroFilterVisible(rows, L"đồng"), { 4 }), "expansion with diacritics");
    check(same(macroFilterVisible(rows, L"xyz"), {}), "no match keeps nothing");
    check(same(macroFilterVisible(rows, L" "), { 0, 3, 4 }), "a space matches rows whose text has one");
    check(same(macroFilterVisible({}, L"vn"), {}), "no rows, no matches");

    check(macroRowMatches(L"", rows[0]), "empty query matches a row");
    check(!macroRowMatches(L"xyz", rows[0]), "unrelated query does not match");

    std::printf("%d/%d macro filter tests passed\n", total - failures, total);
    return failures == 0 ? 0 : 1;
}
