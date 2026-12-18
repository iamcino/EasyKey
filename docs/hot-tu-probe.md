# Hot-TU optimization probe - owner decision required

Outcome: STOP. Per-file /O2 survives the current /GL + /LTCG pipeline, but the
candidate EXE is 756,736 bytes, exceeding the live 715,776-byte budget by 40,960
bytes (40 KiB). No hot-TU optimization or budget increase is applied. The
unapplied tools/hot-tu-candidate.patch is the priced candidate, not build policy.
No /GL-off option is needed: the prerequisite survival test passed. Darius gate
is requested through Garen after the PR opens.

## Prerequisite proof

Rig reference PC, cl 19.52.37029, link 14.52.37029.0. Clean Release rebuilds under
the current project, with only per-file metadata temporarily changed on engine
TUs (Engine, ConvertTool, Macro, MixedWords, MixedModeDecider, SmartSwitchKey,
Vietnamese) and EasyKey.cpp. Project restored byte-for-byte after each build.

Baseline compile: /O1 /Oi /Os /GL. Candidate: /O2 /Oi /Ot /GL on those eight
TUs; all other TUs remain /O1 /Oi /Os /GL. Both link with /LTCG /OPT:REF
/OPT:ICF /DEBUG:NONE and emit EasyKey.map. Compiler/link commands are captured
in external hot-o2-gl-build.stdout.log. Flag-off and candidate are profile-free.

An initial /O2 probe inherited /Os and produced identical code and size. This
was confounded by the size preference, not proof that /GL ignored optimization.
The corrected probe sets per-file FavorSizeOrSpeed=Speed to emit /Ot.

The map resolves the same named Engine.obj function in both artifacts:

```
 0001:0000f620       ?handleMainKey@@YAXAEBGAEB_N@Z 0000000140010620 f   Engine.obj
 0001:0000fd28       ?handleQuickTelex@@YAXAEBGAEB_N@Z 0000000140010d28 f   Engine.obj
 0001:000106a0       ?handleMainKey@@YAXAEBGAEB_N@Z 00000001400116a0 f   Engine.obj
 0001:00010f00       ?checkRestoreIfWrongSpelling@@YA_NAEBH@Z 0000000140011f00 f   Engine.obj
```

The first unwind-covered entry span changes from 1,797 bytes to 171 bytes.
These are **not total function sizes**: the /O2 map has chained unwind entries
for handleMainKey. The map span up to the next public function is 1,800 bytes
before versus 2,144 after, including alignment. No function shrink is claimed.

Disassembly changes registers, prologue, stack usage and control flow, beyond
relocated addresses. Representative excerpts from dumpbin /DISASM:

```
O1 /GL at handleMainKey 0x140010620:
  push rbp; push rbx; push rsi; push rdi
  push r12; push r13; push r14; push r15
  mov rbp,rsp
  sub rsp,38h
  movsxd r9,dword ptr [...]
  movzx r8d,word ptr [rcx]
  imul r11,r9,16h

O2 /Ot /GL at handleMainKey 0x1400116a0:
  mov qword ptr [rsp+10h],rdx
  push rbp; push rbx; push r13; push r14
  mov rbp,rsp
  sub rsp,48h
  movsxd r8,dword ptr [...]
  movzx r9d,word ptr [rcx]
  imul rbx,r8,16h
```

Full map-range disassemblies, both EXEs/maps, the first unwind span hashes and
compiler output are retained in C:/projects/easykey-aaa/codeopt-t3. The entry
spans' raw hashes differ, and the instruction differences above establish that
this is not just an address relocation.

## Measured trade and limits

The linked PKG-02 harness used the same unchanged T0 corpus, 20 repetitions of
100 passes per build. Only engine source files receive /O2 /Ot in the candidate
bench; the linked driver remains /O1. /GL and /LTCG remain enabled. Temporary
CMake source properties were restored. CPU 0 affinity and ABOVE_NORMAL were
verified successful. CMake's Release CRT is /MD; the product uses /MT. This is
an engine bench comparison, not a demonstrated shipped hook speedup.

| Build | Key p50 / p95 ns | Word p50 / p95 ns | System busy |
|---|---:|---:|---:|
| base | 197.236 / 241.290 | 3522.071 / 4308.750 | 67.10% |
| o2 | 181.316 / 211.128 | 3237.786 / 3770.143 | 83.04% |

Observed p50 reduction: 8.07%, with the same 1,268 / 1,800 / 11,700 allocation
counts. This exploratory pair is noisy and has unequal background load; it
does not establish a reliable >=5% gain. Each call includes clock overhead and
100 ns QPC quantization. Baseline variability was already large. Raw outputs
trade-bench-base.stdout.log and trade-bench-o2.stdout.log plus control/load
stderr logs are retained. The committed initial baseline is separate and is
not replaced by this follow-up comparison.

Decision requested: retain /O1 (current policy), or separately authorize a
40,960-byte size trade and a controlled repeat to establish the speed gain.
No candidate code or /GL-off change may be adopted on these measurements.
The live size budget remains unchanged.
