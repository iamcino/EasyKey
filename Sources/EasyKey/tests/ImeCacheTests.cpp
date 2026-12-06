#include "../app-core/ImeGate.h"
#include <cstdio>
#include <initializer_list>
int main() {
    using namespace ImeGate;
    const struct { const char* label; uint32_t thread; uint16_t lang; ImeCacheEvent event; bool query; } rows[] = {
        {"no change",7,0x0411,ImeCacheEvent::None,false},
        {"foreground thread",8,0x0411,ImeCacheEvent::None,true},
        {"layout",7,0x0409,ImeCacheEvent::None,true},
        {"toggle key",7,0x0411,ImeCacheEvent::ToggleKey,true},
        {"mouse up",7,0x0411,ImeCacheEvent::MouseUp,true}
    };
    int failed=0,checks=0;
    for (bool open : {false,true}) {
        ImeOpenCache cache{7,0x0411,true,open};
        for (auto row : rows) {
            ++checks;
            if (imeCacheNeedsQuery(cache,row.thread,row.lang,row.event)!=row.query) {
                ++failed; printf("FAIL query %s open=%d\n",row.label,open);
            }
        }
        cache.valid=false; ++checks;
        if (!imeCacheNeedsQuery(cache,7,0x0411,ImeCacheEvent::None)) ++failed;
        for (uint16_t lang : {0x0409,0x0809,0x0411,0x0412,0x0404,0x0804,0x042a}) {
            ++checks;
            bool composing=lang!=0x0409 && lang!=0x0809;
            if (shouldBypassForIme(open,lang)!=(open && composing)) ++failed;
        }
    }
    printf("%d/%d IME cache decisions passed\n",checks-failed,checks);
    return failed?1:0;
}
