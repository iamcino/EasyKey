# T0 acceptance evidence

## PKG-01


## Baseline and build evidence

Baseline: c2404dfbb6d19179c863d0ea4d2d19c7e8293bd0. Fetched origin/master is 27fd441; git diff 27fd441 c2404df touches only .github/workflows/msbuild.yml (16 added lines). All Release inputs are identical. The worktree follows the specified origin/master base.

MSBuild house path: C:/Program Files (x86)/Microsoft Visual Studio/18/BuildTools/MSBuild/Current/Bin/MSBuild.exe, EasyKey.sln, Configuration=Release, Platform=x64. cl 19.52.37029 (x64); link 14.52.37029.0. Both builds completed successfully.

Before /MAP: 717,312 bytes, SHA256 `85f9e09b35267a18e92315683ce269611a43f99b83122f96b5ec6079fa3134e9`. After /MAP: 717,312 bytes, SHA256 `0eaf274fb9ba5b830ad822a9b1836ea8a2207a3b6074393603541c7a31037c4e`. Size delta: 0 bytes. PE timestamps/PDB identities can differ between relinks; byte identity is not claimed. Local exe is unsigned and is the pre-sign build artifact.

The measured .rsrc is 84,480 bytes, not the earlier 86,016-byte release estimate. The difference is retained as baseline evidence, not forced into the old estimate. Fonts are resource IDs 151 and 152; ID 153 is the updater certificate. One RT_MANIFEST entry is present in this built artifact.

The build upload-artifact path names only EasyKey.exe. Release Package compresses only EasyKey.exe; the release assets enumerate zip/checksums/exe/certificate/version/signature metadata. EasyKey.map is not packaged or uploaded.

Windows baseline: 17/17 CTest targets passed, including linked Engine.cpp targets and EngineStateTests with Engine.cpp included.

Exact Windows CTest output:

```text
Test project C:/projects/easykey-aaa/codeopt-t0/tests-build
      Start  1: EngineTests
 1/17 Test  #1: EngineTests ......................   Passed    2.49 sec
      Start  2: EngineStateTests
 2/17 Test  #2: EngineStateTests .................   Passed    2.89 sec
      Start  3: PacketDeliveryTests
 3/17 Test  #3: PacketDeliveryTests ..............   Passed    2.96 sec
      Start  4: OwnWindowInputTests
 4/17 Test  #4: OwnWindowInputTests ..............   Passed    1.79 sec
      Start  5: CandidateScoreTests
 5/17 Test  #5: CandidateScoreTests ..............   Passed    2.80 sec
      Start  6: VersionTokenTests
 6/17 Test  #6: VersionTokenTests ................   Passed    2.83 sec
      Start  7: PasswordFocusTests
 7/17 Test  #7: PasswordFocusTests ...............   Passed    1.47 sec
      Start  8: AutostartPlanTests
 8/17 Test  #8: AutostartPlanTests ...............   Passed    2.24 sec
      Start  9: MixedContextTests
 9/17 Test  #9: MixedContextTests ................   Passed    1.61 sec
      Start 10: PendingRaceTests
10/17 Test #10: PendingRaceTests .................   Passed    2.89 sec
      Start 11: HeldKeyQueueTests
11/17 Test #11: HeldKeyQueueTests ................   Passed    2.86 sec
      Start 12: HeldKeyAdmitTests
12/17 Test #12: HeldKeyAdmitTests ................   Passed    2.27 sec
      Start 13: EntryVkReadTests
13/17 Test #13: EntryVkReadTests .................   Passed    1.87 sec
      Start 14: Residual1TimeoutFlushTests
14/17 Test #14: Residual1TimeoutFlushTests .......   Passed    2.79 sec
      Start 15: UpdateSignatureTests
15/17 Test #15: UpdateSignatureTests .............   Passed    6.44 sec
      Start 16: UpdateCleanupTests
16/17 Test #16: UpdateCleanupTests ...............   Passed    2.88 sec
      Start 17: HttpBodyTests
17/17 Test #17: HttpBodyTests ....................   Passed    2.70 sec

100% tests passed out of 17

Total Test time (real) =  47.99 sec
```

PKG-01 commit: ac91c0a, pushed to origin/zed/codeopt-t0. Gateway heartbeat and checkpoint posted.


## PKG-03

Eight focused translation units replace EngineTests.cpp: tone, mixed mode, conversion/macro, bypass, data/parsers, game state, app-core, restore/escape. Shared inline driver/state preserves one test configuration across linked test files. Original test function bodies were compared to ac91c0a and are unchanged. EngineTests main keeps the original call order (BugC2 uses a wrapper). All new files registered in CMake and vcxproj/filters with test sources excluded from app build.

Windows: original engine assertions 3647/3647; EngineStateTests 116/116 (94 old + 22 buffer-state checks); golden corpus 66/66; IME cache decisions 26/26. Total CTest targets grew 17 to 19. Linked Engine.obj targets and Engine.cpp-included state TU both pass.

Corpus covers tone-placement quirks, repeated horn rewrite awaw -> U+0103, raw 31/32/33/64-key words and backspaces, overflow state shifts, macro expansion without recursion, app-profile lookup/explicit toggle/foreground return, EN/VN dispatch, exact decider deletion/output bounds at 31/32/33, restore path, and quick-end expansion at capacity. Existing BugC2 corpus remains unchanged.

IME pure decision surface is directly unit-testable. No pure-surface gap. The hook's event classification and real Win32 IME query are not executed by these unit tests; the known stale-pointer toggle classification belongs to T1. Smart-switch foreground dispatch and EN/VN routing are modeled as in the hook; real hook integration is outside T0.

The first corpus probe used the old screen driver, which ignores macro packets and always calls Vietnamese processing. Replaced that driver only in the new corpus with macro packet application and explicit EN dispatch mirroring the hook. These were harness gaps, not product bugs. awaw expectation was pinned to observed current U+0103 behavior. No product changes.

Linux ASan/UBSan: rely on the existing engine-tests-sanitize CI job, with result recorded at close-out. Its Windows-only state cells remain skipped on Linux; the portable linked golden corpus exercises the decider boundaries under sanitizers.

Exact Windows CTest output:

```text
Test project C:/projects/easykey-aaa/codeopt-t0/tests-build
      Start  1: EngineTests
 1/19 Test  #1: EngineTests ......................   Passed    0.38 sec
      Start  2: EngineStateTests
 2/19 Test  #2: EngineStateTests .................   Passed    2.79 sec
      Start  3: PacketDeliveryTests
 3/19 Test  #3: PacketDeliveryTests ..............   Passed    0.02 sec
      Start  4: OwnWindowInputTests
 4/19 Test  #4: OwnWindowInputTests ..............   Passed    0.02 sec
      Start  5: CandidateScoreTests
 5/19 Test  #5: CandidateScoreTests ..............   Passed    0.02 sec
      Start  6: VersionTokenTests
 6/19 Test  #6: VersionTokenTests ................   Passed    0.02 sec
      Start  7: PasswordFocusTests
 7/19 Test  #7: PasswordFocusTests ...............   Passed    0.02 sec
      Start  8: AutostartPlanTests
 8/19 Test  #8: AutostartPlanTests ...............   Passed    0.02 sec
      Start  9: MixedContextTests
 9/19 Test  #9: MixedContextTests ................   Passed    0.02 sec
      Start 10: PendingRaceTests
10/19 Test #10: PendingRaceTests .................   Passed    0.02 sec
      Start 11: HeldKeyQueueTests
11/19 Test #11: HeldKeyQueueTests ................   Passed    0.02 sec
      Start 12: HeldKeyAdmitTests
12/19 Test #12: HeldKeyAdmitTests ................   Passed    0.01 sec
      Start 13: EntryVkReadTests
13/19 Test #13: EntryVkReadTests .................   Passed    0.01 sec
      Start 14: Residual1TimeoutFlushTests
14/19 Test #14: Residual1TimeoutFlushTests .......   Passed    0.01 sec
      Start 15: UpdateSignatureTests
15/19 Test #15: UpdateSignatureTests .............   Passed    1.44 sec
      Start 16: UpdateCleanupTests
16/19 Test #16: UpdateCleanupTests ...............   Passed    0.21 sec
      Start 17: HttpBodyTests
17/19 Test #17: HttpBodyTests ....................   Passed    0.05 sec
      Start 18: GoldenCorpusTests
18/19 Test #18: GoldenCorpusTests ................   Passed    0.02 sec
      Start 19: ImeCacheTests
19/19 Test #19: ImeCacheTests ....................   Passed    0.29 sec

100% tests passed out of 19

Total Test time (real) =   5.89 sec
```

PKG-03 commit: 0cb1958, pushed. Gateway heartbeat and checkpoint posted.


## PKG-04

Pre-sign budget: 717312 bytes, taken from the PKG-01 unsigned local build. post_sign_bytes is the separately measured existing 1.2.6 released exe, not an attempt to sign or compare byte identity with the local artifact. cl 19.52.37029; link 14.52.37029.0. No signing keys accessed.

Checker proof (actual executable, lowered copy is one byte below actual size):

```text
$ check-size-budget.py EasyKey.exe --budget size-budget.json
Pre-sign exe: 717312 bytes; budget: 717312 bytes; delta: +0 bytes

Size gate PASS

exit=0

$ check-size-budget.py EasyKey.exe --budget lowered-budget.json
Pre-sign exe: 717312 bytes; budget: 717311 bytes; delta: +1 bytes

Size gate FAIL: exe exceeds pre_sign_bytes

exit=1
```

Workflow patch: git apply --check against a scratch copy of origin/master:.github/workflows/msbuild.yml: PASS (exit 0, empty stdout/stderr). No .github/workflows file is modified in this branch. The retained summary reports actual exe size; added logic reads the JSON, prints actual and budget, and propagates checker failure.

Ratchet documented: accepted shrinks lower budget; increases require owner approval plus toolchain change.

Reconciled PKG-01 totals: section file bytes 716288 + headers/gaps/overlay 1024 = 717312. .text 448512 file bytes; .pdata union coverage 430675 + residual 17837 = 448512. .rdata approximate map spans and residual reconcile to 161280 (see committed generated report). MixedWordsData span 28592 (17.73%); Vietnamese.obj table spans 556 (0.34%), approximate under LTCG and anonymous constant attribution.

Resources: fonts 52628 + updater certificate 495 + icon frames 26326 + icon group 132 + manifest 2189 + version 836 + menus 74 + string tables 304 + accelerator 16 = payload 83000. Payload 83000 + directory/string/alignment/section padding 1480 = .rsrc 84480. CRT locale PRESENT, iostream ABSENT, stdio float-format PRESENT.

Final PKG-04 Windows run:

```text
Test project C:/projects/easykey-aaa/codeopt-t0/tests-build
      Start  1: EngineTests
 1/19 Test  #1: EngineTests ......................   Passed    0.42 sec
      Start  2: EngineStateTests
 2/19 Test  #2: EngineStateTests .................   Passed    0.02 sec
      Start  3: PacketDeliveryTests
 3/19 Test  #3: PacketDeliveryTests ..............   Passed    0.02 sec
      Start  4: OwnWindowInputTests
 4/19 Test  #4: OwnWindowInputTests ..............   Passed    0.02 sec
      Start  5: CandidateScoreTests
 5/19 Test  #5: CandidateScoreTests ..............   Passed    0.01 sec
      Start  6: VersionTokenTests
 6/19 Test  #6: VersionTokenTests ................   Passed    0.02 sec
      Start  7: PasswordFocusTests
 7/19 Test  #7: PasswordFocusTests ...............   Passed    0.02 sec
      Start  8: AutostartPlanTests
 8/19 Test  #8: AutostartPlanTests ...............   Passed    0.01 sec
      Start  9: MixedContextTests
 9/19 Test  #9: MixedContextTests ................   Passed    0.02 sec
      Start 10: PendingRaceTests
10/19 Test #10: PendingRaceTests .................   Passed    0.02 sec
      Start 11: HeldKeyQueueTests
11/19 Test #11: HeldKeyQueueTests ................   Passed    0.02 sec
      Start 12: HeldKeyAdmitTests
12/19 Test #12: HeldKeyAdmitTests ................   Passed    0.02 sec
      Start 13: EntryVkReadTests
13/19 Test #13: EntryVkReadTests .................   Passed    0.02 sec
      Start 14: Residual1TimeoutFlushTests
14/19 Test #14: Residual1TimeoutFlushTests .......   Passed    0.01 sec
      Start 15: UpdateSignatureTests
15/19 Test #15: UpdateSignatureTests .............   Passed    0.49 sec
      Start 16: UpdateCleanupTests
16/19 Test #16: UpdateCleanupTests ...............   Passed    0.13 sec
      Start 17: HttpBodyTests
17/19 Test #17: HttpBodyTests ....................   Passed    0.02 sec
      Start 18: GoldenCorpusTests
18/19 Test #18: GoldenCorpusTests ................   Passed    0.02 sec
      Start 19: ImeCacheTests
19/19 Test #19: ImeCacheTests ....................   Passed    0.02 sec

100% tests passed out of 19

Total Test time (real) =   1.34 sec
```

Commit PKG-04: this commit; resolved SHA and final CI/PR details are recorded in C:/projects/easykey-aaa/codeopt-t0/evidence-t0.md at close-out.
