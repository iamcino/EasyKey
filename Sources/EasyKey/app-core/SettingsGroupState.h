//
//  SettingsGroupState.h
//  EasyKey
//  Copyright (C) 2026 Cino
//  SPDX-License-Identifier: GPL-3.0-only
//
//  Pure state for the Settings window's Advanced expander and its
//  foldable groups, restored to the original 1.2.7 semantics (owner
//  ruling 2026-12-10): the expander is a full-width row of its own;
//  the groups behind it form an accordion - at most one open at a
//  time; closing the expander resets the group mask to 0, so it
//  always reopens with every group closed. Both the expander flag
//  and the mask are session state: the window opens compact on every
//  launch and no arrangement is persisted or restored.
//

#ifndef SettingsGroupState_h
#define SettingsGroupState_h

//the Settings groups, in row order (ids match the SettingsWindow table)
enum SettingsGroupId {
    SETTINGS_GROUP_TYPING = 1,
    SETTINGS_GROUP_APPEARANCE = 2,
    SETTINGS_GROUP_ENCODING = 3,
    SETTINGS_GROUP_SPELLING = 4,
    SETTINGS_GROUP_QUICK_TYPING = 5,
    SETTINGS_GROUP_APPS = 6,
    SETTINGS_GROUP_SYSTEM = 7,
};

//every bit a mask may legitimately carry
inline int settingsGroupValidMask() {
    return 0xFE; //bits 1..7
}

//a mask with unknown bits dropped, so a corrupt value can never open
//a group that does not exist
inline int settingsGroupSanitize(int mask) {
    return mask & settingsGroupValidMask();
}

inline bool settingsGroupIsOpen(int mask, int group) {
    return (mask & (1 << group)) != 0;
}

//session start: the expander is closed and every group is closed
inline int settingsGroupSessionMask() {
    return 0;
}

//one group header clicked, accordion style: opening a group closes
//every other group, and clicking the one open group closes it, so
//the mask is always either 0 or a single bit; an out-of-range id
//changes nothing
inline int settingsGroupToggleAccordion(int mask, int group) {
    if (group < SETTINGS_GROUP_TYPING || group > SETTINGS_GROUP_SYSTEM)
        return settingsGroupSanitize(mask);
    return settingsGroupIsOpen(mask, group) ? 0 : (1 << group);
}

//the expander row clicked: the flag flips; opening leaves the mask
//as it is (after any close it is already 0), closing resets the
//mask to 0 - the expander always reopens with every group closed
struct SettingsExpanderState {
    int mask;
    bool expanded;
};

inline SettingsExpanderState settingsExpanderToggle(int mask, bool expanded) {
    if (expanded)
        return { 0, false };
    return { settingsGroupSanitize(mask), true };
}

//The clickable band of one group header: the full client width at the
//header row's vertical span. The header is painted on the full-width
//canvas and reads as a full-width row, while the layout rect stops at
//the card inset (SIDE) - testing hits against the layout rect leaves
//the strip beside the card dead, and a click aimed at the chevron at
//the row's right end lands in that strip (field defect, 1.3.0: clicks
//right of the card edge never toggled the group). The band derives
//from the client width the paint code draws on, so it tracks the
//drawn width at every scale and cannot drift from it when widths
//change. Bounds follow PtInRect: left/top inclusive, right/bottom
//exclusive. The scrollbar track is tested before items on
//button-down, so the full-width band never shadows it.
inline bool settingsGroupHeaderHit(int x, int y, int rowTop, int rowBottom, int clientWidth) {
    return x >= 0 && x < clientWidth && y >= rowTop && y < rowBottom;
}

#endif /* SettingsGroupState_h */
