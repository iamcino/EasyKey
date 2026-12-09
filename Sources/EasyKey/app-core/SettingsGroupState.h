//
//  SettingsGroupState.h
//  EasyKey
//  Copyright (C) 2026 Cino
//  SPDX-License-Identifier: GPL-3.0-only
//
//  Pure state for the Settings window's foldable groups (R7a): the
//  open-group bitmask persisted in the registry as vSettingsGroupOpen.
//  Bit (1 << groupId) per group, ids as in the SettingsWindow row
//  table. Several groups may be open at once - toggling one group
//  never touches the others (the single-accordion reset is gone).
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

//every bit a stored mask may legitimately carry
inline int settingsGroupValidMask() {
    return 0xFE; //bits 1..7
}

//first run, before anything is stored: only Typing starts open
inline int settingsGroupDefaultOpen() {
    return 1 << SETTINGS_GROUP_TYPING;
}

//a mask read back from the registry, with unknown bits dropped so a
//corrupt or newer value can never open a group that does not exist
inline int settingsGroupSanitize(int mask) {
    return mask & settingsGroupValidMask();
}

//one group header clicked: flip only its bit, keep every other group
//as it was; an out-of-range id changes nothing
inline int settingsGroupToggle(int mask, int group) {
    if (group < SETTINGS_GROUP_TYPING || group > SETTINGS_GROUP_SYSTEM)
        return settingsGroupSanitize(mask);
    return settingsGroupSanitize(mask) ^ (1 << group);
}

inline bool settingsGroupIsOpen(int mask, int group) {
    return (mask & (1 << group)) != 0;
}

//Expand-all / collapse-all (the link pair on the Input method label
//row): expand sets every group bit, collapse clears them all. The
//enabled predicates drive the links' disabled state - Expand is
//disabled exactly when every group is already open, Collapse exactly
//when none is.
inline int settingsGroupExpandAllMask() {
    return settingsGroupValidMask();
}

inline int settingsGroupCollapseAllMask() {
    return 0;
}

inline bool settingsGroupExpandAllEnabled(int mask) {
    return settingsGroupSanitize(mask) != settingsGroupValidMask();
}

inline bool settingsGroupCollapseAllEnabled(int mask) {
    return settingsGroupSanitize(mask) != 0;
}

//The Advanced container (the single expander that replaced the
//expand-all link pair): one control owns both the container flag and
//the mask. Opening the container expands every group; closing it
//collapses all of them. Individual group toggles never touch the
//flag, so a partial mask with the container open is a stable state -
//the next Advanced click still closes everything.
struct SettingsGroupAdvancedState {
    int mask;
    bool advancedOpen;
};

inline SettingsGroupAdvancedState settingsGroupAdvancedToggle(int mask, bool advancedOpen) {
    (void)mask; //the transition is flag-driven: open always expands all, close always clears
    if (advancedOpen)
        return { settingsGroupCollapseAllMask(), false };
    return { settingsGroupExpandAllMask(), true };
}

//Migration default for the first run that has the container: a stored
//mask with any group open starts with the container open and the mask
//preserved; a zero or absent mask starts closed.
inline bool settingsGroupAdvancedOpenDefault(int mask) {
    return settingsGroupSanitize(mask) != 0;
}

//Placement of the Advanced button on the Input method label row:
//right-aligned opposite the label, so the text bounds end exactly at
//the content right edge. The button is a text span riding that row,
//never a full-width row of its own below the segment.
inline int settingsAdvancedButtonLeft(int contentRight, int textWidth) {
    return contentRight - textWidth;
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
