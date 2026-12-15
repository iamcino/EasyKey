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
