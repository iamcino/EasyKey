// The DLL that Windows on ARM64 loads for ARM64 and for x64 apps alike. It
// is built twice, once for each kind of app, and both halves go into one
// file (tools/package.py). A half opens the text service of its kind, which
// lies beside it, by its full path.

#include <windows.h>

#if defined(_M_ARM64EC)
#define BUILD L"-x64.dll"
#else
#define BUILD L"-arm64.dll"
#endif

static HINSTANCE self;

BOOL WINAPI DllMain(HINSTANCE instance, DWORD reason, LPVOID reserved)
{
    (void)reserved;
    if (reason == DLL_PROCESS_ATTACH) {
        self = instance;
        DisableThreadLibraryCalls(instance);
    }
    return TRUE;
}

// NULL, with the reason in GetLastError, if it cannot be opened. Once open it
// stays, as long as this DLL is asked for anything.
static FARPROC find(const char *name)
{
    wchar_t path[1024];
    const wchar_t ending[] = BUILD;
    DWORD length = GetModuleFileNameW(self, path, ARRAYSIZE(path));
    // In place of ".dll".
    if (length < 4 || length - 4 + ARRAYSIZE(ending) > ARRAYSIZE(path)) {
        SetLastError(ERROR_FILENAME_EXCED_RANGE);
        return NULL;
    }
    for (DWORD i = 0; i < ARRAYSIZE(ending); i++) {
        path[length - 4 + i] = ending[i];
    }
    HMODULE service = LoadLibraryExW(path, NULL, LOAD_WITH_ALTERED_SEARCH_PATH);
    return service ? GetProcAddress(service, name) : NULL;
}

static HRESULT problem(void)
{
    DWORD error = GetLastError();
    return error ? HRESULT_FROM_WIN32(error) : E_FAIL;
}

STDAPI DllGetClassObject(REFCLSID class_id, REFIID interface_id, LPVOID *object)
{
    typedef HRESULT(STDAPICALLTYPE * Get)(REFCLSID, REFIID, LPVOID *);
    Get get = (Get)find("DllGetClassObject");
    if (!get) {
        *object = NULL;
        return problem();
    }
    return get(class_id, interface_id, object);
}

// The text service does not count its own users for this DLL.
STDAPI DllCanUnloadNow(void) { return S_FALSE; }

static HRESULT ask(const char *name)
{
    typedef HRESULT(STDAPICALLTYPE * Ask)(void);
    Ask function = (Ask)find(name);
    return function ? function() : problem();
}

STDAPI DllRegisterServer(void) { return ask("DllRegisterServer"); }

STDAPI DllUnregisterServer(void) { return ask("DllUnregisterServer"); }
