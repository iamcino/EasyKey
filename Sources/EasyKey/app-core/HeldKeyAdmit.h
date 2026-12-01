//
//  HeldKeyAdmit.h
//  EasyKey
//  Copyright (C) 2026 Cino
//  SPDX-License-Identifier: GPL-3.0-only
//
//  Which key events hold-and-reinject (HeldKeyQueue) may hold at all.
//  Production: physical keys only (design debate/claude-omnibox5-design.md
//  section 2); keys other tools inject are typed input, as before.
//
//  The live rig types with SendInput, so all its keys are injected and could
//  never exercise the queue. A TEST-ONLY registry switch,
//  HKCU\SOFTWARE\EasyKey\TestOnlyRigAdmitInjected (DWORD, default absent =
//  OFF, read at hook install), lets the hook also admit injected keys whose
//  dwExtraInfo is exactly EASYKEY_RIG_MARKER, and nothing else. The switch
//  changes only this admit decision: a held rig key follows the same flush
//  rules as a held physical key.
//
//  Pure: no Windows headers.
//

#ifndef HeldKeyAdmit_h
#define HeldKeyAdmit_h

#include <cstdint>

//"OKRG": stamped by the live rig (omnibox-live) on every key it sends.
//Distinct from EASYKEY_EXTRA_INFO 0x4F4B4559, EASYKEY_REPLAY_ENGINE 0x4F4B5245
//and EASYKEY_REPLAY_RAW 0x4F4B5257.
#define EASYKEY_RIG_MARKER ((uint64_t)0x4F4B5247)

//the registry value turns the switch on only when it is exactly 1
inline bool rigAdmitSwitchFromRegValue(int value) {
    return value == 1;
}

//injected: LLKHF_INJECTED; extraInfo: dwExtraInfo, the full pointer-sized value
inline bool heldKeyAdmissible(bool injected, uint64_t extraInfo, bool rigSwitchOn) {
    if (!injected)
        return true;
    return rigSwitchOn && extraInfo == EASYKEY_RIG_MARKER;
}

#endif /* HeldKeyAdmit_h */
