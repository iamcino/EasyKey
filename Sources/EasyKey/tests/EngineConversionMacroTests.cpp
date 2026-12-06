#include "EngineTestSupport.h"

void testVNI() {
    testCfg().inputType = vVNI;
    expectTyping("VNI", "a1", L"á");
    expectTyping("VNI", "a2", L"à");
    expectTyping("VNI", "a3", L"ả");
    expectTyping("VNI", "a4", L"ã");
    expectTyping("VNI", "a5", L"ạ");
    expectTyping("VNI", "a6", L"â");
    expectTyping("VNI", "a8", L"ă");
    expectTyping("VNI", "o7", L"ơ");
    expectTyping("VNI", "u7", L"ư");
    expectTyping("VNI", "d9", L"đ");
    expectTyping("VNI", "vie6t5", L"việt");
    expectTyping("VNI", "tie6ng1", L"tiếng");
    expectTyping("VNI", "ngu7o7i2", L"người");
    expectTyping("VNI", "d9u7o7c5", L"được");
    expectTyping("VNI", "xin chao2", L"xin chào");
    expectTyping("VNI", "a10", L"a");
    expectTyping("VNI", "me5 ", L"mẹ ");
    expectTyping("VNI", "la2 ", L"là ");
    expectTyping("VNI", "ba2 ", L"bà ");
    expectTyping("VNI qwen", "qwen ", L"qwen ");
    expectTyping("VNI qu7 invalid", "qu7 ", L"qu7 ");
    expectTyping("VNI quo7", "quo7 ", L"qu\u01a1 ");
    expectTyping("VNI quo73", "quo73 ", L"qu\u1edf ");
    expectTyping("VNI quo72", "quo72 ", L"qu\u1edd ");
    //Package 0 control (MixedModeDecider plan v2 section 4c): the pure-mode
    //VNI form of the doo token converts, like the Telex controls in testTelex
    expectTyping("VNI do6 control", "do6 ", L"d\u00f4 ");
    //VNI numeric modifiers are not the Telex mark path: au/eu + 7/8 stay raw
    expectTyping("VNI au7 stays raw", "au7 ", L"au7 ");
    expectTyping("VNI eu7 stays raw", "eu7 ", L"eu7 ");
    expectTyping("VNI au8 stays raw", "au8 ", L"au8 ");
    testCfg().mixedEnglish = 1;
    expectTyping("VNI EV me5", "me5 ", L"m\u1eb9 ");
    expectTyping("VNI EV la2", "la2 ", L"l\u00e0 ");
    expectTyping("VNI EV user_id", "user_id ", L"user_id ");
    testCfg().mixedEnglish = 0;
}

static void expectConvert(const char* name, const string& input, const string& expected) {
    total++;
    string actual = convertUtil(input);
    if (actual != expected) {
        failures++;
        printf("FAIL [Convert %s] \"%s\": expected \"%s\", got \"%s\"\n", name, input.c_str(), expected.c_str(), actual.c_str());
    }
}

void testConvert() {
    convertToolFromCode = convertToolToCode = 0;
    //keep case changes no letter
    expectConvert("keep", "Tiếng Việt ABC Hà Nội", "Tiếng Việt ABC Hà Nội");
    convertToolRemoveMark = true;
    expectConvert("remove marks", "Tiếng Việt ĐƯỜNG", "Tieng Viet DUONG");
    convertToolRemoveMark = false;
    convertToolToAllCaps = true;
    expectConvert("all caps", "Tiếng Việt", "TIẾNG VIỆT");
    convertToolToAllCaps = false;
    convertToolToAllNonCaps = true;
    expectConvert("lower", "Tiếng VIỆT", "tiếng việt");
    convertToolToAllNonCaps = false;
    convertToolToCapsEachWord = true;
    expectConvert("each word", "tiếng VIỆT", "Tiếng Việt");
    convertToolToCapsEachWord = false;
}

void testUtf8Conversion() {
    total++;
    if (utf8ToWideString("") != L"" || wideStringToUtf8(L"") != "") {
        failures++;
        printf("FAIL [utf8 empty string]\n");
    }

    total++;
    string sample = "Tiếng Việt có dấu, 123 @#$";
    wstring wsample = L"Tiếng Việt có dấu, 123 @#$";
    if (utf8ToWideString(sample) != wsample || wideStringToUtf8(wsample) != sample) {
        failures++;
        printf("FAIL [utf8 roundtrip]: \"%s\"\n", sample.c_str());
    }

    total++;
    // Invalid UTF-8 sequence should not throw or crash
    string invalid = "\xC0\xAF\x80\xFF";
    try {
        utf8ToWideString(invalid);
    } catch (...) {
        failures++;
        printf("FAIL [utf8 invalid sequence threw exception]\n");
    }
}

void testMacroSerialization() {
    auto check = [](bool ok, const char* label) {
        total++;
        if (!ok) {
            failures++;
            printf("FAIL [macro binary %s]\n", label);
        }
    };
    initMacroMap(nullptr, 0);
    check(!addMacro(string(256, 'a'), "hello"), "reject oversized name");
    check(!addMacro("content", string(65536, 'a')), "reject oversized content");
    check(!addMacro("", "hello"), "reject empty name");
    string multibyteName;
    for (int i = 0; i < 128; i++) multibyteName += "\xc3\xa9";
    check(!addMacro(multibyteName, "hello"), "name limit uses UTF-8 bytes");

    const string maxName(255, 'a'), maxContent(65535, 'b');
    check(addMacro(maxName, maxContent), "accept boundary sizes");
    check(!addMacro(maxName, string(65536, 'c')), "reject oversized update");
    vector<Byte> saved;
    getMacroSaveData(saved);
    vector<Byte> repeated = saved;
    getMacroSaveData(repeated);
    check(repeated == saved, "save replaces previous output");
    initMacroMap(saved.data(), static_cast<int>(saved.size()));
    vector<vector<Uint32>> keys;
    vector<string> names, contents;
    getAllMacro(keys, names, contents);
    check(names.size() == 1 && names[0] == maxName && contents[0] == maxContent,
        "boundary round trip and rejected update preserves content");

    initMacroMap(nullptr, 0);
    addMacro("vn", "Vi\xe1\xbb\x87t Nam");
    addMacro("hn", "Ha Noi");
    getMacroSaveData(saved);
    for (size_t length = 0; length < saved.size(); length++) {
        initMacroMap(saved.data(), static_cast<int>(length));
        getAllMacro(keys, names, contents);
        bool whole = names.size() < 2;
        for (size_t i = 0; i < names.size(); i++)
            whole = whole && ((names[i] == "vn" && contents[i] == "Vi\xe1\xbb\x87t Nam") ||
                (names[i] == "hn" && contents[i] == "Ha Noi"));
        check(whole, "truncated data keeps whole entries only");
    }
    initMacroMap(saved.data(), static_cast<int>(saved.size()));
    check(hasMacro("vn") && hasMacro("hn"), "valid multi-entry round trip");
    initMacroMap(nullptr, static_cast<int>(saved.size()));
    check(!hasMacro("vn"), "null data with positive size");
    initMacroMap(saved.data(), -1);
    check(!hasMacro("vn"), "negative size");
    const Byte emptyName[] = {1, 0, 0, 0, 0};
    initMacroMap(emptyName, sizeof(emptyName));
    getAllMacro(keys, names, contents);
    check(names.empty(), "invalid empty name");
}

void testMacroFileIO() {
    total++;
    addMacro("vn", "Việt Nam");
    addMacro("hn", "Hà Nội");
    const char* testFile = "test_easykey_macro_temp.txt";
    saveToFile(testFile);
    deleteMacro("vn");
    deleteMacro("hn");
    if (hasMacro("vn") || hasMacro("hn")) {
        failures++;
        printf("FAIL [macro delete before file read]\n");
    }
    readFromFile(testFile, false);
    if (!hasMacro("vn") || !hasMacro("hn")) {
        failures++;
        printf("FAIL [macro readFromFile failed to restore macros]\n");
    }

    // Test large macro > 4 KB (e.g. long paragraph or template)
    total++;
    string longContent(5000, 'A');
    for (size_t i = 0; i < 5000; i += 50) {
        longContent[i] = ' ';
    }
    addMacro("longp", longContent);
    saveToFile(testFile);
    deleteMacro("longp");
    readFromFile(testFile, false);
    if (!hasMacro("longp")) {
        failures++;
        printf("FAIL [macro long (>4KB) readFromFile failed to restore]\n");
    }
    // Import uses the same limits as interactive additions and keeps valid rows.
    FILE* oversizedFile = nullptr;
#ifdef _WIN32
    fopen_s(&oversizedFile, testFile, "wb");
#else
    oversizedFile = fopen(testFile, "wb");
#endif
    total++;
    if (!oversizedFile) {
        failures++;
        printf("FAIL [macro oversized import fixture creation]\n");
    } else {
        const string oversizedName(256, 'a');
        const string importData = ";Compatible OpenKey Macro Data file for UniKey*** version=1 ***\n" +
            oversizedName + ":hello\nlarge:" + string(65536, 'b') + "\nvalid:hello\n";
        fwrite(importData.data(), 1, importData.size(), oversizedFile);
        fclose(oversizedFile);
        readFromFile(testFile, false);
        vector<vector<Uint32>> keys;
        vector<string> names, contents;
        getAllMacro(keys, names, contents);
        if (names.size() != 1 || names[0] != "valid" || contents[0] != "hello") {
            failures++;
            printf("FAIL [macro import rejects oversized rows and retains valid rows]\n");
        }
    }
    // A single 10 MB line must not grow memory without bound or crash the
    // import; the oversized row is refused and later valid rows still parse.
    total++;
    {
        FILE* hugeFile = nullptr;
#ifdef _WIN32
        fopen_s(&hugeFile, testFile, "wb");
#else
        hugeFile = fopen(testFile, "wb");
#endif
        if (!hugeFile) {
            failures++;
            printf("FAIL [macro huge-line fixture creation]\n");
        } else {
            const string header = ";Compatible OpenKey Macro Data file for UniKey*** version=1 ***\n";
            fwrite(header.data(), 1, header.size(), hugeFile);
            const string huge = "huge:" + string(10 * 1024 * 1024, 'x') + "\n";
            fwrite(huge.data(), 1, huge.size(), hugeFile);
            const string tail = "after:ok\n";
            fwrite(tail.data(), 1, tail.size(), hugeFile);
            fclose(hugeFile);
            readFromFile(testFile, false);
            if (hasMacro("huge") || !hasMacro("after")) {
                failures++;
                printf("FAIL [macro 10 MB line refused, following row kept]\n");
            }
        }
    }
    remove(testFile);
}

