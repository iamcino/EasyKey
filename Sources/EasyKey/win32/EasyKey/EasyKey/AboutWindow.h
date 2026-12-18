/*----------------------------------------------------------
EasyKey - Vietnamese input for Windows 11.
Copyright (C) 2026 Cino

Based on OpenKey - The Cross platform Open source Vietnamese
Keyboard application.
Copyright (C) 2019 Mai Vu Tuyen
Contact: maivutuyen.91@gmail.com
Github: https://github.com/tuyenvm/OpenKey

SPDX-License-Identifier: GPL-3.0-only

This file is part of EasyKey, a modified version of OpenKey,
released under the GNU General Public License version 3.
See LICENSE and NOTICE.
-----------------------------------------------------------*/
#pragma once
#include "FluentWindow.h"

//version, links and the update check
class AboutWindow : public FluentWindow {
public:
	AboutWindow(const HINSTANCE& hInstance);
	void show();
	//run a manual update check and write the result under the button
	void beginUpdateCheck();
	//an Updater::checkInline result arrived (InlineCheckResult)
	void showCheckResult(const int& result, const string& version);
	//a background check found a newer version while About is open
	void showUpdateFound();
	//an install offer moved on (UpdateStage)
	void showUpdateStage(const int& stage, const string& version);
private:
	//the update button and the row under it follow these states
	enum UpdateState { UPDATE_IDLE, UPDATE_CHECKING, UPDATE_AVAILABLE, UPDATE_DOWNLOADING, UPDATE_INSTALLED };
	int updateState = UPDATE_IDLE;
	string updateVersion; //the newer version, while one is known
	wstring updateStatus; //the line under the button; empty shows nothing, or What's new when an update is known
	void setUpdateState(const int& state, const wstring& status);
	void installUpdate();
	void refit();
protected:
	void layout() override;
	wstring title() const override;
	void onActivate(const int& id) override;
};
