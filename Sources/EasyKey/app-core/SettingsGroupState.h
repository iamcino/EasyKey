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

#endif /* SettingsGroupState_h */
