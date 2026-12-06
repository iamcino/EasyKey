#include "EngineTestSupport.h"

//Version logic from app-core (refactor plan step 3.1): names, packing and the version.json parse
static void expectVersion(const char* name, bool ok) {
    total++;
    if (!ok) {
        failures++;
        printf("FAIL [%s]\n", name);
    }
}

void testVersionInfo() {
    //valid names
    expectVersion("version name 1.0.21 is valid", isVersionName("1.0.21"));
    expectVersion("version name 0.0.0 is valid", isVersionName("0.0.0"));
    expectVersion("version name 255.255.255 is valid", isVersionName("255.255.255"));
    expectVersion("version name 256.0.0 is valid, major is not byte packed", isVersionName("256.0.0"));
    //the two approved tightenings: exactly three components, and minor/patch must fit in a byte
    expectVersion("version name 1.0 is rejected, only two components", !isVersionName("1.0"));
    expectVersion("version name 1.0.21.4 is rejected, four components", !isVersionName("1.0.21.4"));
    expectVersion("version name 1.0.256 is rejected, patch above 255 used to wrap to 0", !isVersionName("1.0.256"));
    expectVersion("version name 1.256.0 is rejected, minor above 255 used to wrap to 0", !isVersionName("1.256.0"));
    //other invalid shapes
    expectVersion("version name empty is rejected", !isVersionName(""));
    expectVersion("version name v1.0.21 is rejected", !isVersionName("v1.0.21"));
    expectVersion("version name 1..2 is rejected", !isVersionName("1..2"));
    expectVersion("version name 1.0.x is rejected", !isVersionName("1.0.x"));
    expectVersion("version name with trailing space is rejected", !isVersionName("1.0.21 "));
    //packing compares as numbers, not as strings
    expectVersion("1.0.9 packs below 1.0.21", versionNumber("1.0.9") < versionNumber("1.0.21"));
    expectVersion("1.0.21 packs below 1.1.0", versionNumber("1.0.21") < versionNumber("1.1.0"));
    expectVersion("1.9.9 packs below 2.0.0", versionNumber("1.9.9") < versionNumber("2.0.0"));
    expectVersion("1.0.21 packs as 0x010015", versionNumber("1.0.21") == 0x010015);
    expectVersion("invalid names pack as 0", versionNumber("1.0.256") == 0 && versionNumber("1.0") == 0);
    //the rollback floor compiled into this build: an update host cannot offer anything older
    expectVersion("rollback floor is 1.2.2", string(MIN_ACCEPTED_VERSION) == "1.2.2");
    expectVersion("1.2.1 is below the rollback floor", !meetsVersionFloor("1.2.1"));
    expectVersion("1.2.2 meets the rollback floor", meetsVersionFloor("1.2.2"));
    expectVersion("1.2.3 is above the rollback floor", meetsVersionFloor("1.2.3"));
    expectVersion("an invalid name is below the rollback floor", !meetsVersionFloor("not-a-version"));
    //host scan: a candidate below the running version is an anomaly (stale or
    //compromised host), so the other host is asked and the max wins; a candidate
    //at or above the running version ends the scan after one connection
    {
        const uint32_t running = versionNumber("1.2.2");
        UpdateHostScan scan;
        expectVersion("candidate equal to running stops the scan", scanUpdateHost(scan, "1.2.2", 0, running));
        expectVersion("equal candidate is the best", scan.best == "1.2.2" && scan.bestHost == 0 && scan.read);
        UpdateHostScan newer;
        expectVersion("candidate above running stops the scan", scanUpdateHost(newer, "1.2.3", 0, running));
        expectVersion("newer candidate is the best", newer.best == "1.2.3");
        UpdateHostScan anomaly;
        expectVersion("candidate below running asks the next host", !scanUpdateHost(anomaly, "1.2.2", 0, versionNumber("1.2.3")));
        expectVersion("anomaly candidate is kept as best so far", anomaly.best == "1.2.2" && anomaly.bestHost == 0);
        expectVersion("next host above running stops the scan", scanUpdateHost(anomaly, "1.2.4", 1, versionNumber("1.2.3")));
        expectVersion("max wins across hosts", anomaly.best == "1.2.4" && anomaly.bestHost == 1);
        UpdateHostScan bothStale;
        scanUpdateHost(bothStale, "1.2.3", 0, versionNumber("1.2.4"));
        scanUpdateHost(bothStale, "1.2.2", 1, versionNumber("1.2.4"));
        expectVersion("max of two stale hosts wins", bothStale.best == "1.2.3" && bothStale.bestHost == 0);
        UpdateHostScan belowFloor;
        expectVersion("candidate below the floor asks the next host", !scanUpdateHost(belowFloor, "1.2.1", 0, running));
        expectVersion("below-floor candidate is not best", belowFloor.best.empty() && belowFloor.read);
        UpdateHostScan unread;
        expectVersion("invalid candidate asks the next host", !scanUpdateHost(unread, "not-a-version", 0, running));
        expectVersion("invalid candidate does not count as read", !unread.read && unread.best.empty());
    }
    //the other packing in the app (EasyKeyHelper::getVersionNumber: major | minor << 8 | patch << 16)
    //must agree with versionNumber after the byte swap Updater::check applies
    {
        auto helperNumber = [](uint32_t major, uint32_t minor, uint32_t patch) {
            return major | (minor << 8) | (patch << 16);
        };
        auto swapped = [](uint32_t h) { return ((h & 0xFF) << 16) | (h & 0xFF00) | ((h >> 16) & 0xFF); };
        expectVersion("helper packing of 1.0.21 agrees with versionNumber", swapped(helperNumber(1, 0, 21)) == versionNumber("1.0.21"));
        expectVersion("helper packing of 2.3.255 agrees with versionNumber", swapped(helperNumber(2, 3, 255)) == versionNumber("2.3.255"));
    }
    //the version.json parse, anchored at latestWinVersion like Updater::check
    {
        string version;
        expectVersion("parse reads the real version.json shape",
            parseLatestVersionName("{\n\t\"latestWinVersion\": {\n\t\t\"versionName\": \"1.0.21\",\n\t\t\"versionCode\": 22\n\t}\n}", version) && version == "1.0.21");
        expectVersion("parse ignores a versionName of an earlier block",
            parseLatestVersionName("{\"other\": {\"versionName\": \"9.9.9\"}, \"latestWinVersion\": {\"versionName\": \"1.0.21\"}}", version) && version == "1.0.21");
        expectVersion("parse fails without latestWinVersion",
            !parseLatestVersionName("{\"other\": {\"versionName\": \"9.9.9\"}}", version));
        expectVersion("parse fails when latestWinVersion has no versionName",
            !parseLatestVersionName("{\"latestWinVersion\": {\"versionCode\": 22}}", version));
        expectVersion("parse fails on an invalid versionName",
            !parseLatestVersionName("{\"latestWinVersion\": {\"versionName\": \"1.0\"}}", version));
        expectVersion("parse fails on truncated json",
            !parseLatestVersionName("{\"latestWinVersion\": {\"versionName\": \"1.0.2", version));
        expectVersion("parse fails on empty text", !parseLatestVersionName("", version));
        {
            std::string candidate;
            auto body = [](const char* v) {
                return std::string("{\"latestWinVersion\": {\"versionName\": \"") + v + "\"}}";
            };
            expectVersion("host candidate prefers the release file when it is newer",
                pickHostVersionCandidate(body("1.2.6"), body("1.2.5"), candidate) && candidate == "1.2.6");
            expectVersion("host candidate prefers the master file when it is newer",
                pickHostVersionCandidate(body("1.2.5"), body("1.2.6"), candidate) && candidate == "1.2.6");
            expectVersion("host candidate accepts equal sources",
                pickHostVersionCandidate(body("1.2.6"), body("1.2.6"), candidate) && candidate == "1.2.6");
            expectVersion("host candidate falls back to master when the release file is missing",
                pickHostVersionCandidate("", body("1.2.6"), candidate) && candidate == "1.2.6");
            expectVersion("host candidate falls back to master when the release file is unreadable",
                pickHostVersionCandidate("not json", body("1.2.6"), candidate) && candidate == "1.2.6");
            expectVersion("host candidate uses the release file when master was not read",
                pickHostVersionCandidate(body("1.2.6"), "", candidate) && candidate == "1.2.6");
            expectVersion("host candidate fails when neither source reads",
                !pickHostVersionCandidate("", "", candidate));
            expectVersion("host candidate leaves the floor to the scan",
                pickHostVersionCandidate(body("1.2.1"), "", candidate) && candidate == "1.2.1");
        }
    }
}

//Binary data of Macro and SmartSwitchKey (refactor plan step 3.4): empty and short
//inputs must load nothing, and well-formed save data must load back unchanged.
void testParserRobustness() {
    //macro: empty, one byte and a zero count all load no macros
    {
        total++;
        const Byte tiny[2] = { 0, 0 };
        initMacroMap(tiny, 0);
        initMacroMap(tiny, 1);
        initMacroMap(tiny, 2);
        vector<vector<Uint32>> keys;
        vector<string> texts, contents;
        getAllMacro(keys, texts, contents);
        if (!texts.empty()) {
            failures++;
            printf("FAIL [macro empty data must load no macros]\n");
        }
    }
    //macro: save data loads back with the same entries
    {
        total++;
        addMacro("zzr1", "round trip one");
        addMacro("zzr2", "round trip two");
        vector<Byte> saved;
        getMacroSaveData(saved);
        initMacroMap(saved.data(), (int)saved.size());
        if (!hasMacro("zzr1") || !hasMacro("zzr2")) {
            failures++;
            printf("FAIL [macro save data must load back]\n");
        }
    }
    //smart switch key: null, short and zero-count data know no app
    {
        total++;
        const Byte tiny[2] = { 0, 0 };
        initSmartSwitchKey(NULL, 0);
        initSmartSwitchKey(tiny, 1);
        initSmartSwitchKey(tiny, 2);
        if (getAppInputMethodStatus("zz-none.exe", 1) != -1) {
            failures++;
            printf("FAIL [smart switch empty data must know no app]\n");
        }
    }
    //smart switch key: save data loads back with the same entries
    {
        total++;
        setAppInputMethodStatus("zz-a.exe", 1);
        setAppInputMethodStatus("zz-b.exe", 0);
        vector<Byte> saved;
        getSmartSwitchKeySaveData(saved);
        initSmartSwitchKey(saved.data(), (int)saved.size());
        if (getAppInputMethodStatus("zz-a.exe", 0) != 1 || getAppInputMethodStatus("zz-b.exe", 1) != 0) {
            failures++;
            printf("FAIL [smart switch save data must load back]\n");
        }
    }
}



//Truncation sweep (package 1 supplement, covering the F2/F3 fixes): a valid blob cut
//at every length must load exactly the entries that are still whole and drop the cut
//one. Before the fixes the parsers read past the end of these buffers (ASan report).
void testParserTruncation() {
    //macro blob, two entries with nonzero text and content lengths:
    //"aa" -> "alpha" ends at byte 12, "bbb" -> "beta" at byte 22
    {
        const Byte emptyData[2] = { 0, 0 };
        initMacroMap(emptyData, 2); //start from an empty macro table
        addMacro("aa", "alpha");
        addMacro("bbb", "beta");
        vector<Byte> blob;
        getMacroSaveData(blob);
        const int firstEnd = 2 + 1 + 2 + 2 + 5; //count, text size, text, content size, content
        const int whole = (int)blob.size();
        expectRobust("macro blob layout is as expected", whole == firstEnd + 1 + 3 + 2 + 4);
        for (int len = 0; len < whole; len++) {
            initMacroMap(blob.data(), len);
            char name[96];
            snprintf(name, sizeof(name), "macro data cut at %d keeps whole entries only", len);
            expectRobust(name, hasMacro("aa") == (len >= firstEnd) && !hasMacro("bbb"));
        }
        initMacroMap(blob.data(), whole);
        expectRobust("macro full blob loads both entries", hasMacro("aa") && hasMacro("bbb"));
    }
    //smart switch blob, two entries with nonzero id lengths:
    //"a.exe" -> 1 ends at byte 9, "bb.exe" -> 0 at byte 17
    {
        const Byte emptyData[2] = { 0, 0 };
        initSmartSwitchKey(emptyData, 2); //start from an empty map
        setAppInputMethodStatus("a.exe", 1);
        setAppInputMethodStatus("bb.exe", 0);
        vector<Byte> blob;
        getSmartSwitchKeySaveData(blob);
        const int firstEnd = 2 + 1 + 5 + 1; //count, id size, id, value
        const int whole = (int)blob.size();
        expectRobust("smart switch blob layout is as expected", whole == firstEnd + 1 + 6 + 1);
        for (int len = 0; len < whole; len++) {
            initSmartSwitchKey(blob.data(), len);
            //prime the lookup cache with a third id: each check below then reads the map,
            //not the value the previous check cached (the prime entry itself is inert)
            getAppInputMethodStatus("zz-prime.exe", 0);
            bool bbLoaded = getAppInputMethodStatus("bb.exe", 1) == 0;
            bool aLoaded = getAppInputMethodStatus("a.exe", 0) == 1;
            char name[96];
            snprintf(name, sizeof(name), "smart switch data cut at %d keeps whole entries only", len);
            expectRobust(name, aLoaded == (len >= firstEnd) && !bbLoaded);
        }
        //a positive size with no data at all loads nothing (the parser has a NULL guard)
        initSmartSwitchKey(NULL, 5);
        getAppInputMethodStatus("zz-prime.exe", 0);
        expectRobust("smart switch NULL data loads nothing", getAppInputMethodStatus("a.exe", 0) == -1);
    }
}

void testQuickEndConsonant() {
    //quick end consonant (g -> ng, h -> nh, k -> ch) had no test coverage at all;
    //the audit sweep found a crash at the typing buffer cap (finding F4).
    //Spelling is switched off so the long filler words below are not treated as
    //foreign words before the quick end check runs.
    testCfg().inputType = vTelex;
    testCfg().checkSpelling = 0;
    testCfg().restoreIfWrongSpelling = 0;
    testCfg().quickEndConsonant = 1;
    expectTyping("QuickEnd", "ag ", L"ang ");
    expectTyping("QuickEnd", "ah ", L"anh ");
    expectTyping("QuickEnd", "ak ", L"ach ");
    //one below the cap the expansion still applies
    expectTyping("QuickEnd", string(28, 'n') + "ag ", wstring(28, L'n') + L"ang ");
    //at the cap (31 chars = MAX_BUFF-1) the word is left as typed; before the F4
    //fix this crashed the engine with a read of an empty map vector
    expectTyping("QuickEnd", string(29, 'n') + "ag ", wstring(29, L'n') + L"ag ");
    expectTyping("QuickEnd", string(29, 'n') + "ak ", wstring(29, L'n') + L"ak ");
    //a consonant before the final key never triggers the expansion, cap or not
    expectTyping("QuickEnd", string(29, 'n') + "tg ", wstring(29, L'n') + L"tg ");
    testCfg().quickEndConsonant = 0;
    testCfg().checkSpelling = 1;
    testCfg().restoreIfWrongSpelling = 1;
}

void testCodeTableInvariants() {
    //unchecked indexing in Macro::convert, Macro::modifyCaseUnicode and
    //ConvertTool relies on these properties of the code table data (finding F5):
    //every row has even length (the case flip moves the index by one within the
    //row), and every key of the Unicode table exists in the other tables with a
    //row at least as long (convert() reuses the index found in table 0)
    for (int t = 0; t < 5; t++) {
        for (const auto& row : _codeTable[t]) {
            char name[96];
            snprintf(name, sizeof(name), "code table %d key 0x%X row length is even", t, row.first);
            expectRobust(name, row.second.size() % 2 == 0);
        }
    }
    for (const auto& row : _codeTable[0]) {
        for (int t = 1; t < 5; t++) {
            auto it = _codeTable[t].find(row.first);
            char name[96];
            snprintf(name, sizeof(name), "code table %d key 0x%X row is at least as long as table 0", t, row.first);
            expectRobust(name, it != _codeTable[t].end() && it->second.size() >= row.second.size());
        }
    }
}

void testMixedWordsParser() {
    //word-list parser (finding F6): the scan for the line end must stop at the
    //end of the data. Before the fix, a last line without a newline made it read
    //past the string (ASan global-buffer-overflow); the built-in data is only
    //safe because the generator happens to end it with a newline.
    unordered_map<string, unsigned short> out;
    parseMixedWords("abc12\ndef34\n", out);
    expectRobust("mixed words: two whole lines parse", out.size() == 2
        && out["abc"] == ((1 << 8) | 2) && out["def"] == ((3 << 8) | 4));
    out.clear();
    parseMixedWords("abc12\ndef34", out);
    expectRobust("mixed words: unterminated last line is dropped", out.size() == 1
        && out.find("abc") != out.end() && out.find("def") == out.end());
    out.clear();
    parseMixedWords("", out);
    expectRobust("mixed words: empty data parses to nothing", out.empty());
    out.clear();
    parseMixedWords("ab\nlong99\n", out);
    expectRobust("mixed words: lines too short for key + codes are skipped", out.size() == 1
        && out["long"] == ((9 << 8) | 9));
}

void testSaveDataLimits() {
    //save-side length limits (finding F7): an entry the binary format cannot
    //represent must be skipped when saving, not written with a truncated
    //length that loses the entry (and risks the ones after it) on load.
    //A name/id of exactly 255 bytes still fits and must round-trip.
    const Byte emptyData[2] = { 0, 0 };
    {
        initSmartSwitchKey(emptyData, 2);
        string id255(255, 'a');
        string id300(300, 'b');
        setAppInputMethodStatus("ok.exe", 0);
        setAppInputMethodStatus(id255, 1);
        setAppInputMethodStatus(id300, 1);
        vector<Byte> blob;
        getSmartSwitchKeySaveData(blob);
        initSmartSwitchKey(blob.data(), (int)blob.size());
        getAppInputMethodStatus("zz-prime.exe", 0); //prime the lookup cache with a third id
        expectRobust("smart switch save: normal entry round-trips", getAppInputMethodStatus("ok.exe", 9) == 0);
        expectRobust("smart switch save: 255-byte id round-trips", getAppInputMethodStatus(id255, 9) == 1);
        expectRobust("smart switch save: 300-byte id is skipped, not corrupted", getAppInputMethodStatus(id300, 9) == -1);
    }
    {
        initMacroMap(emptyData, 2);
        string name255(255, 'c');
        string name300(300, 'd');
        addMacro("ok", "fine");
        addMacro(name255, "boundary");
        addMacro(name300, "too long");
        addMacro("big", string(70000, 'x')); //content over the two-byte length
        vector<Byte> blob;
        getMacroSaveData(blob);
        initMacroMap(blob.data(), (int)blob.size());
        expectRobust("macro save: normal entry round-trips", hasMacro("ok"));
        expectRobust("macro save: 255-byte name round-trips", hasMacro(name255));
        expectRobust("macro save: 300-byte name is skipped, not corrupted", !hasMacro(name300));
        expectRobust("macro save: over-long content is skipped, not corrupted", !hasMacro("big"));
    }
}

void testQuickStartConsonantCap() {
    //T4 fuzz regression: checkQuickConsonant() quickStartConsonant branch set
    //hNCC = _index + 1 without guarding against MAX_BUFF:
    //  - at _index == MAX_BUFF (32), newCharCount became 33 against charData[32]
    //  - at _index == MAX_BUFF - 1 (31), newCharCount became 32 while hData[31] stayed unwritten
    vKeyConfig saved = testCfg();

    auto runQuickStartSeq = [](int count8, const vKeyConfig& cfg) {
        vKeySetConfig(cfg);
        vKeyHandleEvent(vKeyEvent::Mouse, vKeyEventState::MouseDown, 0, cfg, 0, false);
        startNewSession();
        vKeyHandleEvent(vKeyEvent::Keyboard, vKeyEventState::KeyDown, KEY_W, cfg, 0, false);
        for (int i = 0; i < count8; ++i) {
            vKeyHandleEvent(vKeyEvent::Keyboard, vKeyEventState::KeyDown, KEY_8, cfg, 0, false);
        }
        vKeyHandleEvent(vKeyEvent::Keyboard, vKeyEventState::KeyDown, KEY_SLASH, cfg, 1, false);
    };

    vKeyConfig cfg{};
    cfg.language = 1;
    cfg.inputType = vVNI;
    cfg.quickStartConsonant = 1;
    cfg.checkSpelling = 0;
    cfg.restoreIfWrongSpelling = 1;

    //Case 1: _index == MAX_BUFF (32) -> newCharCount must stay <= MAX_BUFF.
    runQuickStartSeq(31, cfg);
    expectRobust("quickStart cap (_index==32): newCharCount <= MAX_BUFF",
        pData->newCharCount <= MAX_BUFF);

    //Case 2: _index == MAX_BUFF - 1 (31) -> expands to 32 with all 32 slots written.
    runQuickStartSeq(30, cfg);
    expectRobust("quickStart cap (_index==31): vRestore with 32 written slots",
        pData->code == vRestore && pData->newCharCount == MAX_BUFF
        && pData->charData[0] == KEY_8 && pData->charData[30] == KEY_U
        && pData->charData[31] == KEY_Q);

    //Case 3: captured 67-byte fuzz input under exact failing mode.
    vKeyConfig fuzzCfg{};
    fuzzCfg.language = 1;
    fuzzCfg.inputType = vVNI;
    fuzzCfg.quickStartConsonant = 1;
    fuzzCfg.quickTelex = 1;
    fuzzCfg.checkSpelling = 0;
    fuzzCfg.restoreIfWrongSpelling = 1;
    fuzzCfg.useMacro = 1;
    fuzzCfg.useMacroInEnglishMode = 1;
    fuzzCfg.autoCapsMacro = 1;
    fuzzCfg.codeTable = 1;
    vKeySetConfig(fuzzCfg);
    vKeyHandleEvent(vKeyEvent::Mouse, vKeyEventState::MouseDown, 0, fuzzCfg, 0, false);
    startNewSession();
    initMacroMap(nullptr, 0);
    addMacro("tm", "nx");
    addMacro("nx", "Nested");
    const string captured = "q8dW@q8W@q8W@q8W@q8dW@?qW@qQW@q8W@q8dW@q8W@q8W@q8W@q8dW@?qW@qW@q8W@";
    bool bounded = true;
    for (char ch : captured) {
        const auto key = charToKeyCode(ch);
        const int caps = (ch >= 'A' && ch <= 'Z') ? 1 : 0;
        vKeyHandleEvent(vKeyEvent::Keyboard, vKeyEventState::KeyDown, key, fuzzCfg, caps, false);
        if (pData->newCharCount > MAX_BUFF) {
            bounded = false;
            break;
        }
        if (pData->code == vRestoreAndStartNewSession) {
            startNewSession();
        }
    }
    expectRobust("quickStart cap (67-byte fuzz repro): newCharCount <= MAX_BUFF", bounded);

    testCfg() = saved;
    vKeySetConfig(saved);
}


