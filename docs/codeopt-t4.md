# T4 evidence - warnings, analysis, fuzz and hardening

Claim 20261206T163304-840036 saved immediately in claim-id.txt.
Worktree C:/projects/easykey-aaa/t4-wt, branch zed/codeopt-t4.
Fetched base 2b75b68 includes PR #157 and the merged bench baseline.
Setup checkpoint 20261206T163750-997dac. W4 baseline checkpoint 20261206T164902-c90baf.

## Instrument limits

MSVC warning and analysis counts apply to the x64 Release product translation units compiled by this project. They do not prove runtime safety, cover other platforms/configurations, or include excluded test TUs. Repeated shared-header diagnostics count once per compiler emission; MSBuild repeats diagnostics in its final summary. Report the MSBuild warning total, not a blind regex count of both sections. ASan can detect instrumented memory errors only on executed paths; Windows ASan does not establish leak freedom. The standalone mutator has no coverage feedback and its execution count is not unique-path coverage. Golden corpus checks are separate from mutation runs. GUI and hook behavior require observed rig evidence.

## Commit 1 - W4

Baseline w4-before.stdout.log: MSBuild 252 Warning(s), 0 Error(s). Build duration 457.58 seconds. /W4 product project only; excluded test sources and CMake test warning levels unchanged. No /wd suppressions.

Source dispositions: unused callback/base-virtual parameters retain descriptive comments with unnamed parameter syntax; unused local result bindings removed while retaining RegisterClassExW; unused game wrappers explicitly maybe_unused because their definitions are retained for test probes. Shadowed locals/parameters renamed without changing binding. MSG wParam initialized so the GetMessage error path cannot forward uninitialized wParam.

Narrowing dispositions preserve existing conversions: engine buffer positions bounded by MAX_BUFF=32 cast to Byte; packet codes are existing byte enum values; grammar backspace increment retains the existing byte representation. VNI keyForAEO and hook output deliberately select the low 16 bits of packed key/character values. Compound mark index is 1..5 shifted 13 (maximum 40960). keyCodeToCharacter's inverse map contains ASCII character-map keys; toupper is applied to those ASCII values. Smart-switch profile storage intentionally packs into signed 8-bit fields, retaining existing low-byte conversion. Converter code-table selections are byte settings; APP_GET_DATA makes the destination's pre-existing registry-int conversion explicit through decltype. No new clamp or configuration interpretation is introduced.

Verification: prior full rebuild 1 remaining shadow warning; final incremental build of both touched TUs 0 Warning(s), 0 Error(s), w4-final.stdout.log. Combined product compilation covers all product TUs at W4. Final size gate PASS 715776 B, delta 0 against budget. Intermediate whole-MSG initialization candidate was 716288 B (+512), rejected before commit; only wParam needs initialization and fits. Release CTest 20/20 in ctest1.stdout.log. GoldenCorpusTests.cpp unchanged. Commit SHA recorded below after commit.
