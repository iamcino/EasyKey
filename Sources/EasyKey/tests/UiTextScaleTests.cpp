//
//  UiTextScaleTests.cpp
//  EasyKey
//  Copyright (C) 2026 Cino
//  SPDX-License-Identifier: GPL-3.0-only
//
//  The Windows Text size read by the Settings window: out of range
//  values fall back to 100, and the window never grows past 90% of
//  the work area width.
//

#include <cstdio>

#include "UiTextScale.h"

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
    check(uiTextScaleSanitize(100) == 100, "sanitize: 100 stays");
    check(uiTextScaleSanitize(150) == 150, "sanitize: 150 stays");
    check(uiTextScaleSanitize(225) == 225, "sanitize: 225 stays");
    check(uiTextScaleSanitize(0) == 100, "sanitize: missing value is 100");
    check(uiTextScaleSanitize(99) == 100, "sanitize: below 100 is 100");
    check(uiTextScaleSanitize(226) == 100, "sanitize: above 225 is 100");
    check(uiTextScaleSanitize(-5) == 100, "sanitize: negative is 100");

    //a 440 DIP window on a 1920 px screen at 96 dpi: 225% is 990 px, fits
    check(uiTextScaleFit(225, 96, 440, 1920) == 225, "fit: 225% fits a 1080p screen at 100%");
    //at 200% display scale the same window at 225% would be 1980 px: capped to 90% of 1920
    {
        int fit = uiTextScaleFit(225, 192, 440, 1920);
        check(fit < 225 && fit >= 100, "fit: capped on a wide dpi");
        check(440LL * 192 * fit / 9600 <= 1920 * 9 / 10, "fit: capped width is within 90%");
        check(440LL * 192 * (fit + 1) / 9600 > 1920 * 9 / 10, "fit: capped as little as needed");
    }
    //a screen narrower than the plain window never shrinks it below 100
    check(uiTextScaleFit(180, 96, 440, 400) == 100, "fit: never below 100");
    check(uiTextScaleFit(100, 96, 440, 400) == 100, "fit: 100 stays 100 on a small screen");
    //unknown sizes leave the stored value alone
    check(uiTextScaleFit(150, 0, 440, 1920) == 150, "fit: unknown dpi keeps the value");
    check(uiTextScaleFit(150, 96, 440, 0) == 150, "fit: unknown work area keeps the value");
    check(uiTextScaleFit(300, 96, 440, 1920) == 100, "fit: out of range value is 100");

    std::printf("UiTextScaleTests: %d/%d passed\n", total - failures, total);
    return failures ? 1 : 0;
}
