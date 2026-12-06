// Probe-only. Include and instantiate exclusively under EASYKEY_HOOK_PROFILE.
#pragma once
#include <cstdio>

namespace HookProfile {
constexpr unsigned Capacity=2048;
struct Sample {
    LONGLONG elapsed, stage[4];
    DWORD vk;
    bool down, admitted;
};
inline Sample samples[Capacity]{};
inline unsigned used=0;
inline unsigned completed=0;
inline LARGE_INTEGER frequency{};
inline bool written=false;
inline void dump() {
    char path[MAX_PATH]{};
    if(!GetEnvironmentVariableA("EASYKEY_HOOK_PROFILE_PATH",path,MAX_PATH)) {
        GetTempPathA(MAX_PATH,path);
        strcat_s(path,"easykey-hook-profile.csv");
    }
    FILE* f=nullptr;
    if(fopen_s(&f,path,"wb") || !f) return;
    fprintf(f,"qpc_hz,%lld\n",frequency.QuadPart);
    fprintf(f,"vk,down,admitted,ticks,foreground,flush,engine_start,engine_end\n");
    for(unsigned i=0;i<used;++i) {
        const auto& s=samples[i];
        fprintf(f,"%lu,%d,%d,%lld,%lld,%lld,%lld,%lld\n",s.vk,s.down,s.admitted,
                s.elapsed,s.stage[0],s.stage[1],s.stage[2],s.stage[3]);
    }
    fclose(f); written=true;
}
struct Scope {
    LARGE_INTEGER start{};
    Sample sample{};
    bool active=false;
    unsigned slot=0;
    Scope(int code,WPARAM message,LPARAM data,bool admitted) {
        // No shared keyboardData pointer: nested SendInput must not corrupt this sample.
        if(code<0 || used>=Capacity) return;
        const auto* event=reinterpret_cast<const KBDLLHOOKSTRUCT*>(data);
        if(event->dwExtraInfo!=EASYKEY_RIG_MARKER || !(event->flags&LLKHF_INJECTED)) return;
        QueryPerformanceCounter(&start);
        if(!frequency.QuadPart) QueryPerformanceFrequency(&frequency);
        sample.vk=event->vkCode;
        sample.down=message==WM_KEYDOWN || message==WM_SYSKEYDOWN;
        sample.admitted=admitted;
        slot=used++;
        active=true;
    }
    void mark(unsigned stage) {
        if(!active) return;
        LARGE_INTEGER now; QueryPerformanceCounter(&now);
        sample.stage[stage]=now.QuadPart-start.QuadPart;
    }
    ~Scope() {
        if(!active) return;
        LARGE_INTEGER end; QueryPerformanceCounter(&end);
        sample.elapsed=end.QuadPart-start.QuadPart;
        samples[slot]=sample;
        ++completed;
        // Fixed buffer, no allocation or file I/O until the capture is complete.
        // Dump is after the stop timestamp; its cost is explicitly excluded.
        if(completed==Capacity && !written) dump();
    }
};
}
