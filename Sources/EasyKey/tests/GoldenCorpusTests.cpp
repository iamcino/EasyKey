#include "EngineTestSupport.h"
#include "../engine/MixedModeDecider.h"

static wstring corpusType(const string& keys, const vKeyConfig& config) {
    vKeySetConfig(config);
    vKeyHandleEvent(vKeyEvent::Mouse,vKeyEventState::MouseDown,0,config,0,false);
    startNewSession();
    wstring text;
    for (char c : keys) {
        Uint16 keyCode = charToKeyCode(c);
        bool isPunctuation = c == '.' || c == '?' || c == '!' || c == '@';
        bool isCaps = (c >= 'A' && c <= 'Z') || c == '?' || c == '!' || c == '@' || c == '_' || c == ':';
        if (config.language) {
            vKeyHandleEvent(vKeyEvent::Keyboard, vKeyEventState::KeyDown, keyCode, config, isCaps ? 1 : 0, false);
        } else {
            pData->code=vDoNothing;
            if (config.useMacro && config.useMacroInEnglishMode)
                vEnglishMode(vKeyEventState::KeyDown,keyCode,isCaps,false);
        }
        if (pData->code == vDoNothing) {
            //the key is passed through to the application
            if (keyCode == KEY_DELETE) {
                if (!text.empty()) text.pop_back();
            } else if (keyCode == KEY_ESC) {
                text += L'|'; //Esc reached the application
            } else if (keyCodeToCharacter(keyCode | (isCaps ? CAPS_MASK : 0))) {
                text += (wchar_t)keyCodeToCharacter(keyCode | (isCaps ? CAPS_MASK : 0));
            } else if (isPunctuation) {
                text += (wchar_t)c;
            } else {
                text += keyCodeToChar(keyCode | (isCaps ? CAPS_MASK : 0));
            }
        } else if (pData->code == vWillProcess || pData->code == vRestore || pData->code == vRestoreAndStartNewSession) {
            for (int i = 0; i < pData->backspaceCount && !text.empty(); i++)
                text.pop_back();
            for (int i = pData->newCharCount - 1; i >= 0; i--)
                sendKeyCode(text, pData->charData[i]);
            if (pData->code == vRestore || pData->code == vRestoreAndStartNewSession)
                sendKeyCode(text, keyCode | (isCaps ? CAPS_MASK : 0));
            if (pData->code == vRestoreAndStartNewSession)
                startNewSession();
        } else if (pData->code == vReplaceMaro) {
            for (int i=0;i<pData->backspaceCount && !text.empty();++i) text.pop_back();
            for (auto ch : pData->macroData) sendKeyCode(text,ch);
        }
    }
    return text;
}

static void expectCorpus(const char* label,const string& keys,const wstring& expected) {
    ++total;
    auto actual=corpusType(keys,testCfg());
    if (actual!=expected) {
        ++failures;
        printf("FAIL [%s] %s: expected %s, got %s\n",label,keys.c_str(),toUtf8(expected).c_str(),toUtf8(actual).c_str());
    }
}

// These rows pin current behavior, including non-recursive macro expansion.
static void corpus() {
    testCfg().inputType = vTelex;
    const struct { const char* keys; const wchar_t* output; } tones[] = {
        {"hoaf", L"ho\u00e0"}, {"hoas", L"ho\u00e1"},
        {"quys", L"qu\u00fd"}, {"giaf", L"gi\u00e0"},
        {"uows", L"\u01b0\u1edb"}, {"vieejt~", L"vieejt"},
        {"awaw", L"\u0103"}, {"dd", L"\u0111"}
    };
    for (auto row : tones) expectCorpus("T0 tone/restore/BugC2", row.keys, row.output);
    testCfg().checkSpelling = 0;
    testCfg().restoreIfWrongSpelling = 0;
    for (int n : {31, 32, 33, 64}) {
        expectCorpus("T0 MAX_BUFF raw/shift", string(n,'n'), wstring(n,L'n'));
        expectCorpus("T0 MAX_BUFF backspace", string(n,'n')+"<", wstring(n-1,L'n'));
    }
    testCfg().quickEndConsonant = 1;
    const struct { int filler; const wchar_t* tail; } caps[] = {
        {28, L"ang "}, {29, L"ag "}, {30, L"ag "}, {31, L"ag "}
    };
    for (auto row : caps)
        expectCorpus("T0 quickConsonant cap", string(row.filler,'n')+"ag ", wstring(row.filler,L'n')+row.tail);
    testCfg().quickEndConsonant = 0;
    testCfg().checkSpelling = 1;
    testCfg().restoreIfWrongSpelling = 1;
    initMacroMap(nullptr,0);
    addMacro("tm","nx"); addMacro("nx","Nested");
    testCfg().useMacro = 1;
    expectCorpus("T0 macro nesting one level only", "tm ", L"nx");
    expectCorpus("T0 nested key typed directly", "nx ", L"Nested");
    testCfg().language = 0;
    testCfg().useMacroInEnglishMode = 0;
    expectCorpus("T0 EN macro off", "tm ", L"tm ");
    testCfg().useMacroInEnglishMode = 1;
    expectCorpus("T0 EN macro on", "tm ", L"nx");
    testCfg().language = 1;
    testCfg().useMacro = 0;
    initMacroMap(nullptr,0);
    // Config changes model the app's EN/VN toggle between sessions.
    const struct { int language; const wchar_t* output; } modes[] = {
        {0,L"dd"}, {1,L"\u0111"}, {0,L"dd"}, {1,L"\u0111"}
    };
    for (auto row : modes) {
        testCfg().language=row.language;
        expectCorpus("T0 EN/VN switching", "dd", row.output);
    }
    initSmartSwitchKey(nullptr,0);
    expectRobust("T0 unseen app probe", peekAppInputMethodStatus("t0-editor.exe")==-1);
    expectRobust("T0 unseen foreground stores VN", getAppInputMethodStatus("t0-editor.exe",1)==-1);
    expectRobust("T0 same foreground cached VN", getAppInputMethodStatus("t0-editor.exe",0)==1);
    setAppInputMethodStatus("t0-editor.exe",0);
    expectRobust("T0 explicit toggle stores EN", peekAppInputMethodStatus("t0-editor.exe")==0);
    expectRobust("T0 foreground change unseen", getAppInputMethodStatus("t0-terminal.exe",1)==-1);
    expectRobust("T0 foreground return restores EN", getAppInputMethodStatus("t0-editor.exe",1)==0);

    // Free tone placement (vFreeMark=1) equivalence across all tone-key positions
    testCfg().freeMark = 1;
    testCfg().inputType = vTelex;
    testCfg().useModernOrthography = 1;
    const struct { const char* keys; const wchar_t* output; } freeMarkEquiv[] = {
        // thuong: all tone-key positions and single-w / double-w variants
        {"thuwowngf ", L"th\u01b0\u1eddng "}, {"thuongwf ", L"th\u01b0\u1eddng "},
        {"thuwowfng ", L"th\u01b0\u1eddng "}, {"thuwfowng ", L"th\u01b0\u1eddng "},
        {"thufwowng ", L"th\u01b0\u1eddng "}, {"thuofngw ", L"th\u01b0\u1eddng "},
        {"thuowngf ", L"th\u01b0\u1eddng "}, {"thuowfng ", L"th\u01b0\u1eddng "},
        // vowel-cluster + tone combinations in freeMark mode
        {"muwownf ", L"m\u01b0\u1eddn "}, {"mufwown ", L"m\u01b0\u1eddn "}, {"muwfown ", L"m\u01b0\u1eddn "},
        {"luwowngf ", L"l\u01b0\u1eddng "}, {"lufwowng ", L"l\u01b0\u1eddng "}, {"luwfowng ", L"l\u01b0\u1eddng "},
        {"nguwowif ", L"ng\u01b0\u1eddi "}, {"ngufwowi ", L"ng\u01b0\u1eddi "}, {"nguwfowi ", L"ng\u01b0\u1eddi "},
        {"dduwowcj ", L"\u0111\u01b0\u1ee3c "}, {"ddujwowc ", L"\u0111\u01b0\u1ee3c "}, {"dduwjowc ", L"\u0111\u01b0\u1ee3c "},
        {"huwowngs ", L"h\u01b0\u1edbng "}, {"huswowng ", L"h\u01b0\u1edbng "}, {"huwsowng ", L"h\u01b0\u1edbng "},
        {"cuwowis ", L"c\u01b0\u1edbi "}, {"cuswowi ", L"c\u01b0\u1edbi "}, {"cuwsowi ", L"c\u01b0\u1edbi "},
        {"tuowir ", L"t\u01b0\u1edfi "}, {"turowi ", L"t\u01b0\u1edfi "},
        {"buwowms ", L"b\u01b0\u1edbm "}, {"buswowm ", L"b\u01b0\u1edbm "}, {"buwsowm ", L"b\u01b0\u1edbm "},
        {"uwowngs ", L"\u01b0\u1edbng "}, {"uswowng ", L"\u01b0\u1edbng "}, {"uwsowng ", L"\u01b0\u1edbng "},
        {"uwowis ", L"\u01b0\u1edbi "}, {"uswowi ", L"\u01b0\u1edbi "}, {"uwsowi ", L"\u01b0\u1edbi "},
        {"toans ", L"to\u00e1n "}, {"tosan ", L"to\u00e1n "},
        {"hoaf ", L"ho\u00e0 "}, {"hofa ", L"ho\u00e0 "},
        {"huyeenf ", L"huy\u1ec1n "}, {"hufyeen ", L"huy\u1ec1n "}, {"huyfeen ", L"huy\u1ec1n "},
        {"tieengs ", L"ti\u1ebfng "}, {"tiseeng ", L"ti\u1ebfng "}, {"tieseng ", L"ti\u1ebfng "},
        {"vieetj ", L"vi\u1ec7t "}, {"vijeet ", L"vi\u1ec7t "}, {"viejet ", L"vi\u1ec7t "},
        {"chuyeenr ", L"chuy\u1ec3n "}, {"churyeen ", L"chuy\u1ec3n "}, {"chuyreen ", L"chuy\u1ec3n "},
        {"ngoaij ", L"ngo\u1ea1i "}, {"ngojai ", L"ngo\u1ea1i "},
        {"khuyaf ", L"khu\u1ef3a "}, {"khufya ", L"khu\u1ef3a "},
        {"thuys ", L"thu\u00fd "}, {"thusy ", L"thu\u00fd "},
        {"loaij ", L"lo\u1ea1i "}, {"lojai ", L"lo\u1ea1i "},
        {"nghieengs ", L"nghi\u1ebfng "}, {"nghieseng ", L"nghi\u1ebfng "},
        {"khuyeens ", L"khuy\u1ebfn "}, {"khusyeen ", L"khuy\u1ebfn "}, {"khuyseen ", L"khuy\u1ebfn "},
        {"quyeenr ", L"quy\u1ec3n "}, {"quyreen ", L"quy\u1ec3n "}, {"quyeren ", L"quy\u1ec3n "},
        {"xuyeens ", L"xuy\u1ebfn "}, {"xusyeen ", L"xuy\u1ebfn "}, {"xuyseen ", L"xuy\u1ebfn "},
        {"duwowngf ", L"d\u01b0\u1eddng "}, {"dufwowng ", L"d\u01b0\u1eddng "}, {"duwfowng ", L"d\u01b0\u1eddng "},
        {"suwowngs ", L"s\u01b0\u1edbng "}, {"suswowng ", L"s\u01b0\u1edbng "}, {"suwsowng ", L"s\u01b0\u1edbng "},
    };
    for (auto row : freeMarkEquiv) expectCorpus("139 freeMark equiv", row.keys, row.output);
    testCfg().freeMark = 0;

    // VNI repeated tone key after intervening letters: keep tone, do not strip to tieng1
    testCfg().inputType = vVNI;
    expectCorpus("139 VNI tie61ng1", "tie61ng1 ", L"ti\u1ebfng ");
    expectCorpus("139 VNI tie61ng1 no-space", "tie61ng1", L"ti\u1ebfng");
    expectCorpus("139 VNI vie61t1", "vie61t1 ", L"vi\u1ebft ");
    expectCorpus("139 VNI nguo72i2", "nguo72i2 ", L"ng\u01b0\u1eddi ");
    expectCorpus("139 VNI ma1y1", "ma1y1 ", L"m\u00e1y ");
    // Negative: consecutive double-tap in VNI still undoes to literal digit; different tone replaces
    expectCorpus("139 VNI a11 undo", "a11 ", L"a1 ");
    expectCorpus("139 VNI a12 replace", "a12 ", L"\u00e0 ");
    testCfg().inputType = vTelex;
}

static void deciderBoundaries() {
    // Synthetic candidates isolate the existing decider bound; no product mutation.
    const struct { int shown, raw, current; bool restore, fix; } rows[] = {
        {26,20,4,false,true}, {27,20,4,false,false}, // deletion 31 vs 32
        {20,26,4,false,true}, {20,27,4,false,true}, // output 31 vs 32
        {20,28,4,false,false},
        {27,20,3,true,true}, {28,20,3,true,false},
        {20,26,3,true,true}, {20,27,3,true,true}, {20,28,3,true,false}
    };
    Uint32 raw[] = {KEY_T,KEY_E,KEY_S,KEY_T};
    for (auto row : rows) {
        MixedModeDecider d;
        MixedWord last;
        last.keys.assign(row.raw,KEY_A); last.vietnamese.assign(row.shown,KEY_A);
        last.score=0; last.contextBefore=0; last.english=false;
        d.setMixedLastForTest(last);
        MixedWordInput in{};
        in.keys="test"; in.changed=row.restore; in.spellingOk=true;
        in.valid=true; in.spaceFollows=true; in.fixLastEnabled=true;
        in.rawKeys=raw; in.rawCount=4; in.vietnamese=raw;
        in.vietnameseCount=row.current; in.shownLength=row.current;
        auto result=d.decide(in);
        expectRobust("T0 decider fix bound",result.fixLast==row.fix);
        expectRobust("T0 decider restore bound",result.restore==row.restore);
        if (result.fixLast) {
            expectRobust("T0 exact deletion bound", result.lastShownCount+1+row.current<MAX_BUFF);
            expectRobust("T0 exact output bound",result.lastText.size()+1+(row.restore?4:row.current)<=MAX_BUFF);
        }
    }
}
int main() {
    pData=(vKeyHookState*)vKeyInit();
    corpus(); deciderBoundaries();
    printf("%d/%d T0 golden corpus checks passed\n",total-failures,total);
    return failures?1:0;
}
