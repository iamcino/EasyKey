# T3 evidence - engine bench, hook probe, hot-TU decision

Claim: 20261206T142454-0559a7, saved immediately in claim-id.txt.
Initial gateway checkpoint: 20261206T143113-514b00.
Worktree C:/projects/easykey-aaa/t3-wt, branch zed/codeopt-t3.
Fetched origin/master base 2f691905422232e0e636ecca641f5edfc15d1c30.
PR #156 merge 39c497a is in that base. Repo default commit identity.

## Commit 1

27b76dc2c0bddceb37889731ab66fd6ec7c96c82, pushed immediately; heartbeat renewed.
Gateway checkpoint 20261206T145131-eff641.

Instrument limits before numbers: bench replaces ordinary C++ new/new[] in its TU only. Direct malloc/realloc, aligned new, Win32 heaps, DLL internals and OS allocations are blind spots. Pre-main describes the bench executable including test support/CRT, not the product EXE. Cold init, mouse/session-reset and fixture allocations are excluded from steady-state census. Per_key and per_word are disjoint counts during ordinary calls and space-finalization calls, respectively, per 100 corpus passes. Per-word time is summed engine keyboard time divided by corpus typing sessions, including multiword rows, excluding driver/setup/passthrough. Two steady_clock reads per engine call; no overhead subtraction. Nominal clock period 1 ns, observed Windows ticks quantized to 100 ns. p50/p95 summarize repetition averages, not individual-event latency tails.

Rig reference PC, Intel Xeon E-2286M, 8 logical CPUs. MSVC 19.52.37029, x64 /O1 /GL /LTCG. 20 repetitions per linkage mode, 100 unchanged T0 corpus passes per repetition: 49,300 ordinary calls, 700 finalization calls, 2,800 typing sessions. CPU 0 affinity and ABOVE_NORMAL requested for bench subprocess. Builds ended before collection; no cl/link process observed immediately before capture. Shared desktop activity, virtualization, background services and CPU frequency remain uncontrolled. Large timing spread means these samples do not resolve a 5% gain.

| Mode | Key p50/p95 ns | Word p50/p95 ns | pre_main | per_key | per_word |
|---|---:|---:|---:|---:|---:|
| linked | 172.914 / 219.554 | 3087.750 / 3920.607 | 1268 | 1800 | 11700 |
| included | 421.758 / 498.970 | 7531.393 / 8910.179 | 1268 | 1800 | 11700 |

Raw bench-linked.stdout.log and bench-included.stdout.log contain every repetition and empty interval measurement. Counts identical across all repetitions. Committed tools/bench-baseline.json and docs/engine-bench.md contain limits and spread. Allocation gate PASS; negative lowered baseline copy pre_main=0 FAIL exit 1 with `linked.pre_main: 1268 > 0` (allocation-bite.stdout.log). Patch codeopt-t3/msbuild-bench-gate.patch also committed as tools/msbuild-bench-gate.patch; git apply --check PASS. It was later applied to msbuild.yml and removed from tools/; it remains in git history. Windows-only allocation gate; no latency CI gate. Nightly soft concept documented with min(25%, max(3 sigma / baseline_mean, 10%)); no nightly implementation.

Release CTest 20/20 (ctest.stdout.log), including EngineStateTests with Engine.cpp included and GoldenCorpusTests linked. Golden corpus source untouched. The first repeated smoke replay failed three smart-switch fixture assumptions because map initialization retains last-key cache. Harness now moves the cache to a sentinel through the public setter before every pass, outside measured engine calls; all replay assertions pass. No product change to this behavior.

## Commit 2

b882efac7d6ee012c6b9e5bfbfbf5bba680073bc, pushed immediately, heartbeat renewed. Gateway checkpoint 20261206T150006-91cba0.

Before-profile and flag-off builds both 715776 B, delta 0. Every PE section hash identical, including .text and .rsrc; flag-off-proof.json. Builds baseline-release and flag-off-release. Flag-off size gate PASS. Probe build completed, 720384 B, both EASYKEY_HOOK_PROFILE and EASYKEY_TEST_RIG explicitly enabled only in subprocess CL environment. Flag unset in project defaults. QPC frequency 10000000 Hz (100 ns ticks), mean empty interval 33.38 ns over 10000 samples (easykey-t3-qpc.txt under user TEMP). Values are quantized; individual zero intervals do not mean zero overhead. No QPC overhead subtraction.

Real-hook replay and Release journey are BLOCKED and unmeasured. Native UI helper initially timed out; recovered window listing, launched probe and replay rig in active console session 2 as Garen. activate_window repeatedly failed with `failed to activate captured window`, including documented fresh-selection/get_window recovery. Initial screenshots show occluding desktop content, not valid app evidence. No screenshots are represented as a typing pass. Test launcher SW_HIDE was suspected; rig changed to show its surface explicitly, but activation still failed. Foreground guard sent no events; no profile CSV exists. Therefore p50/p95/p99, sample count acceptance, p99 <0.5 ms and shipped typing journey are NOT passed. Coordinator informed at gateway 20261206T145406-1cc95c and 20261206T145640-2faac8; manual foreground action requested in chat. Registry switch was absent before test, temporarily set to 1; restore status recorded at handback.

Replay tool sends marker-stamped SendInput pairs only while its own edit window is foreground. Scope selects those real-hook events, records up to 2048, including admission flag. tools/report-hook-profile.py requires >=1000 admitted events before summarizing; it will not fabricate absent measurements. Stage contributors and the 0.5 ms bar can be reported only after capture. Pending evidence is explicitly documented in docs/hook-profile.md.

## Commit 3

PKG-14 prerequisite PASS: per-file /O2 /Ot survives /GL + /LTCG. Actual command line in hot-o2-gl-build.stdout.log; map and disassembly in flag-off.* and hot-o2-gl.*. handleMainKey moves 0x140010620 -> 0x1400116a0 and prologue changes from eight saved registers and 0x38 stack space to four saved registers and 0x48. Original first unwind span 1797 B, candidate first span 171 B; these are NOT total function sizes. Candidate has chained unwind entries. Contiguous map spans up to next public function are 1800 B -> 2144 B, including padding. Full map-range dumpbin outputs are retained. No function shrink claimed. Earlier gateway's 1797 ->171 shorthand refers only to first unwind entry, clarified here.

Initial /O2 inherited /Os and was identical; recorded in hot-probe-inherited-Os.json as a confounded probe, not a /GL verdict. Corrected per-file FavorSizeOrSpeed=Speed emits /Ot. Eight candidate TUs: Engine, ConvertTool, Macro, MixedModeDecider, MixedWords, SmartSwitchKey, Vietnamese, EasyKey.cpp. Others remain /O1 /Os. Both build with /GL and link /LTCG. Every temporary project/CMake edit restored byte-for-byte; no product optimization adopted.

Candidate EXE 756736 B vs live budget 715776 B, +40960 B (40 KiB). Live size checker FAIL exit 1 (hot-size-gate.stdout.log). Flag-off EXE PASS. STOP for owner decision, reported gateway 20261206T145737-94ac3b. No budget raise. /GL-off is unnecessary because survival passed and was not applied.

Trade follow-up: same linked harness/corpus, 20 repetitions x100 each, driver /O1 unchanged; only engine TUs /O2 /Ot in candidate, /GL+LTCG retained. CPU 0 and ABOVE_NORMAL verified successful (trade-bench-*.stderr.log). System busy 67.10% baseline, 83.04% candidate. CMake bench CRT /MD differs from product /MT; this is not proof of shipped hook improvement. Two reads per callback, 100 ns quantization, large shared-rig variance.

| Follow-up | Key p50 / p95 ns | Word p50 / p95 ns |
|---|---:|---:|
| /O1 baseline | 197.236 / 241.290 | 3522.071 / 4308.750 |
| /O2 /Ot candidate | 181.316 / 211.128 | 3237.786 / 3770.143 |

Observed reduction 8.07%, exploratory and not reliable proof of >=5% gain under unequal load. Original committed baseline remains unchanged. Counts remain 1268/1800/11700. Trade: 40 KiB over budget for this noisy observed improvement. Recommendation: retain /O1 unless owner separately approves size trade and a controlled repeat. Unapplied tools/hot-tu-candidate.patch and docs/hot-tu-probe.md capture the decision; Darius gate dispatch requested from Garen after PR opens.

Final CTest: 20/20 (final-ctest.stdout.log); both linked and included bench replay assertions green. GoldenCorpusTests.cpp identical to origin/master. Two git apply --check proofs PASS: workflow allocation gate and unapplied hot-TU candidate. No product optimization/budget/workflow policy changed.

## Close-out

Third commit SHA, PR and remaining UI evidence pending. No merge performed. Required acceptance remains incomplete because hook replay and shipped typing could not be observed. Do not interpret bench or flag-off byte identity as a substitute for those checks.
