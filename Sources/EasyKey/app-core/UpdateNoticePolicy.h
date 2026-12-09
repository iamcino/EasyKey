#pragma once

//Whether discovering a newer version may also raise the flyout
//notice. A check the user ran inline (About open, result written
//into the window) must not be accompanied by the flyout - the
//inline status line is the result. Background discovery keeps
//the notice, it is the only surface that reports it.
enum UpdateNotice {
	UPDATE_NOTICE_ANNOUNCE,
	UPDATE_NOTICE_INLINE_ONLY
};

inline UpdateNotice updateNoticeForCheck(const bool& inlineCheck) {
	return inlineCheck ? UPDATE_NOTICE_INLINE_ONLY : UPDATE_NOTICE_ANNOUNCE;
}
