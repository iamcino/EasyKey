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
#include "AboutWindow.h"
#include "Updater.h"

#define WINDOW_WIDTH 400

enum {
	ID_HOME = 1, ID_GITLAB, ID_RELEASES, ID_RELEASES_GITLAB, ID_OPENKEY, ID_UPDATE
};

AboutWindow::AboutWindow(const HINSTANCE& hInstance) : FluentWindow(hInstance) {
}

void AboutWindow::show() {
	create(title(), WINDOW_WIDTH, NULL);
}

wstring AboutWindow::title() const {
	return TR("Giới thiệu EasyKey", "About EasyKey");
}

void AboutWindow::layout() {
	int layoutWidth = clientWidth();
	int pad = s(24);
	int y = s(24);

	//the V badge, the name and the version
	int badge = s(56);
	addBadge(makeRect(pad, y, badge, badge));
	int x = pad + badge + s(16);
	int textW = layoutWidth - pad - x;
	addText(L"EasyKey", makeRect(x, y - s(4), textW, s(38)), fontDisplay);
	addText(TR("Bộ gõ tiếng Việt cho Windows 11", "Vietnamese keyboard for Windows 11"), makeRect(x, y + s(34), textW, s(20)), fontBody, pal.sub);
	addText(TR("Phiên bản ", "Version ") + EasyKeyHelper::getVersionString(), makeRect(x, y + s(54), textW, s(18)), fontCaption, pal.sub);
	y += s(84);

	//links, one row each, with a small logo for GitHub and GitLab; the Releases row has one link per site
	const DWORD gitlabOrange = 0xFFFC6D26;
	struct { int id; LPCTSTR label; LPCTSTR link; int mark; } rows[] = {
		{ ID_HOME, TR("Trang chủ", "Home page"), _T("github.com/iamcino/EasyKey"), MARK_GITHUB },
		{ ID_GITLAB, L"GitLab", _T("gitlab.com/cino-group/easykey"), MARK_GITLAB },
		{ ID_RELEASES, TR("Các phiên bản", "Releases"), L"GitHub", MARK_GITHUB },
		{ ID_OPENKEY, TR("Dựa trên", "Based on"), TR("OpenKey của Mai Vũ Tuyên (GPLv3)", "OpenKey by Mai Vũ Tuyên (GPLv3)"), MARK_NONE },
	};
	const int rowCount = sizeof(rows) / sizeof(rows[0]);
	int rowH = s(44), left = pad, right = layoutWidth - pad;
	addCard(makeRect(left, y, right - left, rowH * rowCount));
	for (int i = 0; i < rowCount; i++) {
		if (i > 0)
			addDivider(left + 1, right - 1, y);
		addText(rows[i].label, makeRect(left + s(14), y, s(120), rowH), fontBody);
		int linkRight = right - s(14);
		if (rows[i].id == ID_RELEASES) {
			int gitlabW = linkWidth(L"GitLab", MARK_GITLAB);
			addLink(ID_RELEASES_GITLAB, L"GitLab", linkRight - gitlabW, y + s(10), rowH - s(20), MARK_GITLAB, gitlabOrange);
			linkRight -= gitlabW + s(20);
		}
		int linkW = linkWidth(rows[i].link, rows[i].mark);
		addLink(rows[i].id, rows[i].link, linkRight - linkW, y + s(10), rowH - s(20), rows[i].mark,
			rows[i].mark == MARK_GITLAB ? gitlabOrange : rows[i].mark == MARK_GITHUB ? pal.text : 0);
		y += rowH;
	}
	y += s(16);

	wstring update = TR("Kiểm tra cập nhật", "Check for updates");
	addButton(ID_UPDATE, update, makeRect(pad, y, buttonWidth(update), s(32)), true);
	addText(L"© 2026 Cino", makeRect(pad, y, layoutWidth - pad * 2, s(32)), fontCaption, pal.sub, 2);
	y += s(32);
	if (!updateStatus.empty()) {
		//the manual check's result, kept while About stays open
		addText(updateStatus, makeRect(pad, y + s(6), layoutWidth - pad * 2, s(18)), fontCaption, pal.sub);
		y += s(24);
	}
	y += s(22);
	contentHeight = y;
}

void AboutWindow::beginUpdateCheck() {
	updateStatus = TR("Đang kiểm tra bản mới…", "Checking for updates…");
	relayout();
	if (!Updater::checkInline(hWnd)) {
		//another updater job is running and will not report here:
		//fall back to the last known state instead of a hanging text
		const string& known = Updater::availableVersion();
		updateStatus = known.empty() ?
			TR("Một lượt kiểm tra khác đang chạy…", "Another check is already running…") :
			TR("↑ Cập nhật lên ", "↑ Update to ") + utf8ToWideString(known);
		relayout();
	}
}

void AboutWindow::showCheckResult(const int& result, const string& version) {
	switch (result) {
	case INLINE_UPDATE_AVAILABLE:
		updateStatus = TR("↑ Cập nhật lên ", "↑ Update to ") + utf8ToWideString(version);
		break;
	case INLINE_FAILED:
		updateStatus = TR("Chưa kiểm tra được bản mới", "Could not check for updates");
		break;
	default:
		updateStatus = TR("✓ Đã là bản mới nhất", "✓ Up to date");
		break;
	}
	relayout();
}

void AboutWindow::onActivate(const int& id) {
	switch (id) {
	case ID_HOME:
		ShellExecute(NULL, _T("open"), _T("https://github.com/iamcino/EasyKey"), NULL, NULL, SW_SHOWNORMAL);
		break;
	case ID_GITLAB:
		ShellExecute(NULL, _T("open"), _T("https://gitlab.com/cino-group/easykey"), NULL, NULL, SW_SHOWNORMAL);
		break;
	case ID_RELEASES:
		ShellExecute(NULL, _T("open"), _T("https://github.com/iamcino/EasyKey/releases"), NULL, NULL, SW_SHOWNORMAL);
		break;
	case ID_RELEASES_GITLAB:
		ShellExecute(NULL, _T("open"), _T("https://gitlab.com/cino-group/easykey/-/releases"), NULL, NULL, SW_SHOWNORMAL);
		break;
	case ID_OPENKEY:
		ShellExecute(NULL, _T("open"), _T("https://github.com/tuyenvm/OpenKey"), NULL, NULL, SW_SHOWNORMAL);
		break;
	case ID_UPDATE:
		beginUpdateCheck();
		break;
	}
}
