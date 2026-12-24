# Typing cases

About 1,000 cases: the keys typed and the text that must come out. The
checker is `corpus/checker.py`; `run-checker.sh` launches it. The rules
behind the cases are in [`docs/spec.md`](../docs/spec.md).

## Case format (JSON lines)

Required fields: `id`, `mode`, `keys`, `expect_text`, `source`, `covers`.

```json
{"id": "telex-tone-a-s", "mode": "telex", "keys": ["a","s"], "expect_text": "á", "source": "observed:1.3.8", "covers": "spec 2.2"}
```

Evidence rules:
- Pending slot: `evidence_pending: true`, `expect_text: null`,
  `source: "placeholder:observed"`.
- Backed case: string `expect_text` and source prefix
  `observed:`, `decision:`, or `probe:`.

Optional fields:
- `surface`: `tsf` or `hook` (unknown values fail shape).
- `supersedes`: 1.x case id this 2.0 row intentionally replaces.
  A 2.0 row that shares `(mode, keys)` with a 1.x row but has a
  different `expect_text` must declare that 1.x id, or the checker
  fails with **undeclared contradiction**. In `--engine` mode a
  superseded 1.x row is skipped only when the replacing row is loaded
  in the same checker invocation, uses the same mode and key sequence in
  the default context, and expects different text; the replacement
  itself still executes. Context-specific probe rows (surface, private
  dictionary, `expect_state`) coexist with the default 1.x row. A
  `supersedes` value that does not name a conflicting 1.x row with the
  same mode and key sequence fails shape as **stale/invalid supersedes**.
- `private_dict`: object fixture for C-PDICT.
- `expect_state`: object fixture for the settings of a case.

## Boundary encoding

A comma boundary is a literal `","` token in `keys`. `{ENTER}` expects
`\r` and `{TAB}` expects `\t`.

## Checker usage

```bash
python corpus/checker.py                  # shape + evidence (C-SHAPE)
python corpus/checker.py --engine <exe>   # drive engine line protocol
python corpus/checker.py corpus/fixtures/neg/<file>.jsonl  # must fail
```

Negative fixtures under `corpus/fixtures/neg/` each fail with a named
error: guessed/unsourced, unknown surface, undeclared contradiction.

## Engine line protocol (`--engine`)

1. Checker spawns `<exe>` once (Python scripts via `python <path>`).
2. For each evidence-backed case it writes one JSON line on stdin:
   `{"id","mode","keys"}` plus optional `surface` / `private_dict` /
   `expect_state` when present.
3. Engine replies with one UTF-8 line: bare produced text, or
   `{"id":"…","text":"…"}`.
4. Pending cases are never sent. Mismatches print
   `MISMATCH <id>: expected=… got=…` and the checker exits 1.

Test engine: `corpus/tools/echo_engine.py` joins keys; against
`corpus/fixtures/protocol-3case.jsonl` every case mismatches.

## Files

| File | Role |
|---|---|
| `cases-1x.jsonl` | 450 rows observed on 1.3.8 |
| `cases-2x.jsonl` | 2.0-specific rows; intentional 1.x differences carry `supersedes` |
| `cases-dict.jsonl` | bundled dictionary rows (`surface: tsf`, `context.dictionary: true`) |
| `cases-frame.jsonl` | coverage slots and the VNI fix |
| `cases-probe.jsonl` | rows observed on 1.3.9 |
| `cases-tsf.jsonl` | rows observed through the text service |
| `legacy-registry-map.jsonl` | which value each setting of 1.x changes; not typing cases |
| `fixtures/neg/` | shape negatives that must fail |
| `tools/echo_engine.py` | protocol test engine |

Enter reads back as CRLF in some hosts; the checker accepts that for a
case that sends `{ENTER}`.
