// Test-side instrument. The golden corpus stays the source of replay inputs.
#include <cstdlib>
#include <new>
#include <cstdint>
namespace census {
// Constant initialized before any dynamic initialization in this executable.
enum Phase { PreMain, Idle, Key, Word };
static Phase phase = PreMain;
static std::uint64_t counts[4]{};
static void count() { ++counts[phase]; }
}
void* operator new(std::size_t n) {
    if (void* p=std::malloc(n?n:1)) { census::count(); return p; }
    throw std::bad_alloc();
}
void* operator new[](std::size_t n) { return ::operator new(n); }
void operator delete(void* p) noexcept { std::free(p); }
void operator delete[](void* p) noexcept { std::free(p); }
void operator delete(void* p,std::size_t) noexcept { std::free(p); }
void operator delete[](void* p,std::size_t) noexcept { std::free(p); }

#include "EngineTestSupport.h"
#ifdef EASYKEY_BENCH_INCLUDED
#include "../engine/Engine.cpp"
#endif
namespace census {
using Clock=std::chrono::steady_clock;
static std::uint64_t keyCalls, wordCalls, sessions;
static double keyNs, wordNs;
static bool active;
static void event(const vKeyEvent& event,const vKeyEventState& state,
                  const Uint16& data,const vKeyConfig& config,
                  const Uint8& caps=0,const bool& control=false) {
    if(active && event==vKeyEvent::Mouse) ++sessions;
    if (!active || event!=vKeyEvent::Keyboard) {
        vKeyHandleEvent(event,state,data,config,caps,control); return;
    }
    // Word-finalization allocations belong to the delimiter event, disjoint
    // from ordinary keys. No driver string/vector allocation is counted here.
    bool word=data==KEY_SPACE;
    phase=word?Word:Key;
    auto a=Clock::now();
    vKeyHandleEvent(event,state,data,config,caps,control);
    auto b=Clock::now();
    phase=Idle;
    double ns=std::chrono::duration<double,std::nano>(b-a).count();
    if(word) { ++wordCalls; wordNs+=ns; }
    else { ++keyCalls; keyNs+=ns; }
}
static void english(const vKeyEventState& state,const Uint16& data,const bool& caps,const bool& control) {
    if(!active) { vEnglishMode(state,data,caps,control); return; }
    bool word=data==KEY_SPACE; phase=word?Word:Key;
    auto a=Clock::now(); vEnglishMode(state,data,caps,control); auto b=Clock::now(); phase=Idle;
    double ns=std::chrono::duration<double,std::nano>(b-a).count();
    if(word) { ++wordCalls; wordNs+=ns; } else { ++keyCalls; keyNs+=ns; }
}
}
#define vKeyHandleEvent census::event
#define vEnglishMode census::english
#define main goldenMain
#include "GoldenCorpusTests.cpp"
#undef main
#undef vKeyHandleEvent
#undef vEnglishMode

int main(int argc,char** argv) {
    census::phase=census::Idle;
    int repetitions=argc>1?std::atoi(argv[1]):20;
    if(repetitions<20) return 2;
    pData=(vKeyHookState*)vKeyInit();
    // Cold init is not pre-main or steady-state work; explicitly excluded.
    corpus(); deciderBoundaries();
    if(failures) return 1;
    double clockPairNs=0;
    for(int i=0;i<10000;++i) {
        auto a=census::Clock::now(); auto b=census::Clock::now();
        clockPairNs+=std::chrono::duration<double,std::nano>(b-a).count();
    }
    printf("{\"schema\":1,\"mode\":\"%s\",\"pre_main\":%llu,\"clock_period_ns\":%.9g,\"empty_interval_ns\":%.9g,\"repetitions\":[",
#ifdef EASYKEY_BENCH_INCLUDED
           "included",
#else
           "linked",
#endif
           (unsigned long long)census::counts[census::PreMain],
           1e9*census::Clock::period::num/census::Clock::period::den,clockPairNs/10000);
    for(int r=0;r<repetitions;++r) {
        census::counts[census::Key]=census::counts[census::Word]=0;
        census::keyCalls=census::wordCalls=census::sessions=0;
        census::keyNs=census::wordNs=0;
        census::active=true;
        for(int batch=0;batch<100;++batch) {
            // initSmartSwitchKey clears the map but retains its last-key cache.
            // Move that cache off the golden fixture before each fresh replay.
            setAppInputMethodStatus("bench-reset.exe",0);
            corpus();
        }
        census::active=false;
        printf("%s{\"key_ns\":%.9g,\"word_ns\":%.9g,\"keys\":%llu,\"words\":%llu,\"per_key\":%llu,\"per_word\":%llu}",
               r?",":"",(census::keyNs+census::wordNs)/(census::keyCalls+census::wordCalls),(census::keyNs+census::wordNs)/census::sessions,
               (unsigned long long)census::keyCalls,(unsigned long long)census::wordCalls,
               (unsigned long long)census::counts[census::Key],(unsigned long long)census::counts[census::Word]);
    }
    printf("]}\n");
    return failures?1:0;
}
