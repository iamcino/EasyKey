//
//  UiTextScale.h
//  EasyKey
//  Copyright (C) 2026 Cino
//  SPDX-License-Identifier: GPL-3.0-only
//
//  The Windows "Text size" setting (Accessibility > Text size), which
//  Windows keeps as TextScaleFactor, a percent from 100 to 225. The
//  Settings window grows with it as a whole, so its fixed layout keeps
//  its proportions, but never past 90% of the screen's work area width.
//

#ifndef UiTextScale_h
#define UiTextScale_h

//the value Windows stored, or 100 when it is missing or out of range
inline int uiTextScaleSanitize(int percent) {
    return (percent < 100 || percent > 225) ? 100 : percent;
}

//the text scale a window widthDip wide may take at this dpi: the
//stored one, lowered until the window fits in 90% of workWidthPx,
//never below 100 (a narrow screen keeps the normal size)
inline int uiTextScaleFit(int percent, int dpi, int widthDip, int workWidthPx) {
    percent = uiTextScaleSanitize(percent);
    if (dpi <= 0 || widthDip <= 0 || workWidthPx <= 0)
        return percent;
    //the window is widthDip * dpi / 96 * percent / 100 pixels wide
    long long room = (long long)workWidthPx * 9 / 10;
    long long fit = room * 96 * 100 / ((long long)widthDip * dpi);
    if (fit < percent)
        percent = (int)fit;
    return percent < 100 ? 100 : percent;
}

#endif /* UiTextScale_h */
