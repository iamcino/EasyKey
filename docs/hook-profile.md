# Hook latency probe

`EASYKEY_HOOK_PROFILE` is unset in the project and Release builds. All probe
includes, state, QPC calls, stage marks and file output are preprocessor guarded.
The rig-only build also defines `EASYKEY_TEST_RIG` and reads
HKCU\SOFTWARE\EasyKey\TestOnlyRigAdmitInjected=1 at hook installation.
Restore that value after testing. No registry value enables the profile in a
shipped artifact.

Build from a VS developer shell with CL containing
`/DEASYKEY_HOOK_PROFILE /DEASYKEY_TEST_RIG`, then rebuild Release. Clear CL and
rebuild before shipping. Baseline and flag-off rebuild were both 715,776 bytes,
size delta 0. Every PE section hash matched, including all executable code and
resources (external flag-off-proof.json). Only the PE build timestamp can differ.

The scope begins at hook entry before product logic and ends via RAII on every
return, including early returns. It snapshots event metadata directly from the
entry argument, independent of the shared slot and nested SendInput. It selects
only LLKHF_INJECTED events with EASYKEY_RIG_MARKER and stores 2,048 events in a
fixed buffer. Sample slots are reserved on entry so re-entry cannot overrun the
buffer. Once every reserved sample completes, it writes CSV to the environment
variable EASYKEY_HOOK_PROFILE_PATH, default `%TEMP%/easykey-hook-profile.csv`.
File output is after the final stop timestamp, outside measured latency.

Stage timestamps are cumulative from entry: after foreground handling, after
password/held-key flush, immediately before engine, immediately after engine.
Zero stage values mean the path did not reach the mark or elapsed time was
below tick resolution; they are not zero-cost evidence.
Elapsed includes downstream CallNextHookEx and synchronous injection processing;
nested EasyKey self-injections are not separate rig samples. Time between OS
event delivery and hook invocation, device latency, physical keyboard firmware,
and work performed after callback return are excluded. The dump cost and scope
bookkeeping after the stop read are excluded. QPC and branch overhead are added
by the probe and are never subtracted. Pre-timestamp eligibility checks and
return epilogue are below this scope's resolution. This replay path is not a
measurement of physical keyboard end-to-end latency.

Build tools/HookReplay.cpp as a Windows executable with user32.lib, /MT,
/std:c++17 /EHsc /utf-8. It creates a dedicated native edit window and sends
1,100 ASCII key pairs at a nominal 15 ms timer cadence, every event carrying
the rig marker. It pauses whenever its own window is not foreground, so no
synthetic text goes into unrelated windows. The fixed input repeats
`tieengs vieetj nam ` and saves UTF-8 text under `%TEMP%`. It also records a
10,000-sample QPC empty-interval mean and frequency. Compile with
EASYKEY_RIG_SPOT for a one-phrase Release journey instead of the long capture.
Screenshot and text must both be inspected; a launched process is not proof.

The owner-approved probe-build bar is p99 < 0.5 ms over at least 1,000 events.
Report p50/p95/p99 and the observed sample count. If exceeded, inspect stage
durations in the slow tail; do not tune product code to chase the bar in T3.

## Rig execution status

Probe EXE built successfully (720,384 bytes); flag-off Release size gate PASS at 715,776 bytes. QPC frequency 10,000,000 Hz (100 ns ticks); 10,000 empty intervals averaged 33.38 ns, demonstrating quantization rather than zero overhead.

Real-hook capture completed on the rig (2026-12-06 22:31 +07, coordinator-run replay after the seat session's window-activation failure): 2,048 events (1,024 keydown), p50 0.96 ms, p95 8.4 ms, p99 12.6 ms against the 0.5 ms bar - bar FAIL on the callback scope as defined. Slow-tail stage means (top 1%): post_engine 13.38 ms dominates (downstream CallNextHookEx plus synchronous injection/replay-window processing); EasyKey's own pre-CallNextHookEx stages sum to about 0.12 ms (engine 0.016 ms). The numbers prove the hook's own compute is far under the bar; they do not prove physical-keyboard end-to-end latency. Typing journey: 1,100 replayed keys composed correctly on the probe build (screenshot + text evidence in the T3 bundle). Full gate verdict: PASS as an honest measurement (Darius, 2026-12-06).
