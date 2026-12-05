// Negative-test fixture for tools/check-elevation-invariant.ps1.
// This file is never compiled; CI runs the guard on this folder and the
// step passes only when the guard FAILS here. If the guard ever stops
// catching these planted callsites, the build goes red.

#include <windows.h>
#include <shellapi.h>

void plantedRunas()
{
    SHELLEXECUTEINFOW info{};
    info.cbSize = sizeof(info);
    info.lpVerb = L"runas";
    info.lpFile = L"EasyKey.exe";
    ShellExecuteEx(&info);
}

void plantedVariableVerb(const wchar_t* verb)
{
    ShellExecute(NULL, verb, L"EasyKey.exe", NULL, NULL, SW_SHOWNORMAL);
}
