//
//  VersionTokenTests.cpp
//  EasyKey
//  Copyright (C) 2026 Cino
//  SPDX-License-Identifier: GPL-3.0-only
//
//  Pure helper that expands the {version} token in What's New text.
//

#include <cstdio>
#include <string>

#include "VersionToken.h"

static int failures = 0;
static int total = 0;
static void check(bool cond, const char* label) {
    ++total;
    if (!cond) {
        ++failures;
        std::printf("FAIL [%s]\n", label);
    }
}

int main() {
    const std::wstring ver = L"1.2.7";

    //1. single token replaced
    check(expandVersionToken(L"new in {version}.", ver) == L"new in 1.2.7.",
          "1: single token replaced");

    //2. multiple tokens replaced
    check(expandVersionToken(L"{version} and {version}", ver) == L"1.2.7 and 1.2.7",
          "2: multiple tokens replaced");

    //3. no token returns text unchanged
    check(expandVersionToken(L"no token here", ver) == L"no token here",
          "3: no token unchanged");

    //4. token at start
    check(expandVersionToken(L"{version} is here", ver) == L"1.2.7 is here",
          "4: token at start");

    //5. token at end
    check(expandVersionToken(L"ends with {version}", ver) == L"ends with 1.2.7",
          "5: token at end");

    //6. unknown token {foo} left untouched
    check(expandVersionToken(L"has {foo} token", ver) == L"has {foo} token",
          "6: unknown token untouched");

    //7. empty version removes token
    check(expandVersionToken(L"v{version}x", L"") == L"vx",
          "7: empty version removes token");

    if (failures) {
        std::printf("%d of %d checks failed\n", failures, total);
        return 1;
    }
    std::printf("VersionTokenTests: %d/%d passed\n", total, total);
    return 0;
}
