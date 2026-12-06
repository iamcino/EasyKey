// Local Windows test rig. Synthetic events traverse the installed real LL hook.
#define WIN32_LEAN_AND_MEAN
#include <windows.h>
#include <cstdio>
#include <string>
static HWND edit;
static unsigned sent=0;
static const char corpus[]="tieengs vieetj nam ";
#ifdef EASYKEY_RIG_SPOT
static constexpr unsigned Limit=sizeof(corpus)-1;
#else
static constexpr unsigned Limit=1100;
#endif
static LRESULT CALLBACK windowProc(HWND hwnd,UINT msg,WPARAM wp,LPARAM lp) {
    if(msg==WM_CREATE) {
        edit=CreateWindowExW(WS_EX_CLIENTEDGE,L"EDIT",L"",WS_CHILD|WS_VISIBLE|ES_MULTILINE|ES_AUTOVSCROLL|WS_VSCROLL,
                             10,10,700,380,hwnd,nullptr,GetModuleHandleW(nullptr),nullptr);
        SendMessageW(edit,EM_SETLIMITTEXT,100000,0);
        SetTimer(hwnd,1,15,nullptr);return 0;
    }
    if(msg==WM_TIMER) {
        // The rig owns its editable window; do not send into another app.
        if(GetForegroundWindow()!=hwnd) return 0;
        SetFocus(edit);
        if(sent<Limit) {
            WORD vk=LOBYTE(VkKeyScanA(corpus[sent%(sizeof(corpus)-1)]));
            INPUT keys[2]{};
            for(auto& key:keys) { key.type=INPUT_KEYBOARD;key.ki.wVk=vk;key.ki.dwExtraInfo=0x4F4B5247; }
            keys[1].ki.dwFlags=KEYEVENTF_KEYUP;
            if(SendInput(2,keys,sizeof(INPUT))!=2) { KillTimer(hwnd,1);SetWindowTextW(hwnd,L"T3 rig - SendInput failed");return 0; }
            ++sent;
        } else {
            KillTimer(hwnd,1);
            wchar_t text[10000]{};GetWindowTextW(edit,text,10000);
            char path[MAX_PATH]{};GetEnvironmentVariableA("EASYKEY_RIG_TEXT_PATH",path,MAX_PATH);
            if(!path[0]) { GetTempPathA(MAX_PATH,path);
#ifdef EASYKEY_RIG_SPOT
                strcat_s(path,"easykey-t3-release-text.txt");
#else
                strcat_s(path,"easykey-t3-probe-text.txt");
#endif
            }
            if(path[0]) {
                int n=WideCharToMultiByte(CP_UTF8,0,text,-1,nullptr,0,nullptr,nullptr);
                std::string bytes(n,'\0');WideCharToMultiByte(CP_UTF8,0,text,-1,bytes.data(),n,nullptr,nullptr);
                FILE* f=nullptr;if(!fopen_s(&f,path,"wb")) { fwrite(bytes.data(),1,n-1,f);fclose(f); }
            }
            wchar_t title[128]{};swprintf_s(title,L"EasyKey T3 rig - %u keys replayed, %u hook events",sent,2*sent);
            SetWindowTextW(hwnd,title);
        }
        return 0;
    }
    if(msg==WM_DESTROY) { PostQuitMessage(0);return 0; }
    return DefWindowProcW(hwnd,msg,wp,lp);
}
int WINAPI wWinMain(HINSTANCE instance,HINSTANCE,PWSTR,int show) {
    LARGE_INTEGER frequency{},a{},b{};QueryPerformanceFrequency(&frequency);
    LONGLONG ticks=0;for(int i=0;i<10000;++i) {
        QueryPerformanceCounter(&a);QueryPerformanceCounter(&b);ticks+=b.QuadPart-a.QuadPart;
    }
    char timerPath[MAX_PATH]{};GetTempPathA(MAX_PATH,timerPath);strcat_s(timerPath,"easykey-t3-qpc.txt");
    FILE* timerFile=nullptr;if(!fopen_s(&timerFile,timerPath,"wb")) {
        fprintf(timerFile,"qpc_hz=%lld; mean_empty_interval_ns=%.9g; samples=10000\n",frequency.QuadPart,1e9*ticks/frequency.QuadPart/10000.0);
        fclose(timerFile);
    }
    WNDCLASSW cls{};cls.lpfnWndProc=windowProc;cls.hInstance=instance;cls.lpszClassName=L"EasyKeyT3Rig";
    cls.hbrBackground=(HBRUSH)(COLOR_WINDOW+1);RegisterClassW(&cls);
    HWND hwnd=CreateWindowW(cls.lpszClassName,L"EasyKey T3 rig - replaying",WS_OVERLAPPEDWINDOW,
                            CW_USEDEFAULT,CW_USEDEFAULT,740,450,nullptr,nullptr,instance,nullptr);
    // Test launchers may pass SW_HIDE. This rig requires a visible edit surface
    // and must never silently inject into whichever other window is active.
    ShowWindow(hwnd,SW_SHOWNORMAL);SetForegroundWindow(hwnd);SetFocus(edit);
    MSG msg;while(GetMessageW(&msg,nullptr,0,0)>0) { TranslateMessage(&msg);DispatchMessageW(&msg); }
    return 0;
}
