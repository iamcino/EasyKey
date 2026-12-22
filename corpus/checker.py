#!/usr/bin/env python3
"""EasyKey 2.0 conformance corpus checker.

Machine-runnable corpus: JSON-lines cases, input key sequences ->
expected output/state. Rules enforced here:

Shape / evidence discipline (always):
- every case carries id, mode, keys, expect_text, source, covers;
- a case is either evidence_pending (expect_text null, source
  placeholder:observed) or evidence-backed (expect_text a string,
  source observed:<ref>, decision:<ref>, or probe:<ref>);
  anything else is guessed evidence and fails the checker;
- optional fields: surface (tsf|hook), supersedes (record id),
  private_dict (object|null), expect_state (object|null);
- unknown surface values fail with a named error;
- a 2.0 case that shares (mode, keys) with a 1.x row but has a
  different expect_text must declare supersedes=<that record id>, else
  the checker fails with undeclared contradiction;
- pending cases are counted and reported, never executed and
  never counted as passing behavior;
- duplicate case ids fail with file:line;
- zero cases fail (return 2) unless --allow-empty-frame is given.

Engine protocol (--engine <exe|script>):
- spawn the engine once; for each evidence-backed case write one JSON
  line on stdin and read one UTF-8 line of produced text on stdout;
- pending cases are skipped; mismatches are reported per case id;
- exit 1 on any mismatch, 0 when all executed cases match.
"""
from __future__ import annotations

import json
import subprocess
import sys
from pathlib import Path

ALLOWED_SOURCES = ("observed:", "decision:", "probe:")
ALLOWED_SURFACES = frozenset({"tsf", "hook"})
CORPUS_DIR = Path(__file__).resolve().parent
RECORD_PATH = CORPUS_DIR / "cases-1x.jsonl"


class ShapeError(ValueError):
    """Named shape / evidence rule failure."""


def _is_pending(case: dict) -> bool:
    return case.get("evidence_pending") is True


def _validate_optional_fields(case: dict, loc: str) -> None:
    if "surface" in case and case["surface"] is not None:
        surface = case["surface"]
        if not isinstance(surface, str) or surface not in ALLOWED_SURFACES:
            raise ShapeError(
                f"{loc}: unknown surface {surface!r} "
                f"(allowed: {sorted(ALLOWED_SURFACES)})"
            )
    if "supersedes" in case and case["supersedes"] is not None:
        if not isinstance(case["supersedes"], str) or not case["supersedes"]:
            raise ShapeError(f"{loc}: supersedes must be a non-empty string")
    if "private_dict" in case and case["private_dict"] is not None:
        if not isinstance(case["private_dict"], dict):
            raise ShapeError(f"{loc}: private_dict must be an object or null")
    if "context" in case and case["context"] is not None:
        if not isinstance(case["context"], dict):
            raise ShapeError(f"{loc}: context must be an object or null")
    if "expect_state" in case and case["expect_state"] is not None:
        if not isinstance(case["expect_state"], dict):
            raise ShapeError(f"{loc}: expect_state must be an object or null")


def load_cases(path: Path):
    cases = []
    for lineno, line in enumerate(path.read_text(encoding="utf-8").splitlines(), 1):
        line = line.strip()
        if not line or line.startswith("#"):
            continue
        case = json.loads(line)
        loc = f"{path}:{lineno}"
        for field in ("id", "mode", "keys", "expect_text", "source", "covers"):
            if field not in case:
                raise ShapeError(f"{loc}: missing field {field!r}")
        pending = _is_pending(case)
        if pending:
            if case["expect_text"] is not None or case["source"] != "placeholder:observed":
                raise ShapeError(
                    f"{loc}: pending case must have null expect_text "
                    "and placeholder source"
                )
        else:
            if not isinstance(case["expect_text"], str):
                raise ShapeError(f"{loc}: evidence-backed case needs string expect_text")
            source = case["source"]
            if not isinstance(source, str) or not source.startswith(ALLOWED_SOURCES):
                raise ShapeError(
                    f"{loc}: guessed/unsourced case "
                    f"(source must start with {ALLOWED_SOURCES})"
                )
            if not case["keys"]:
                raise ShapeError(f"{loc}: evidence-backed case needs a key sequence")
        if not isinstance(case["keys"], list):
            raise ShapeError(f"{loc}: keys must be a list")
        _validate_optional_fields(case, loc)
        cases.append((case, lineno))
    return cases


def _keys_tuple(keys) -> tuple:
    return tuple(keys)


def partition_executable_cases(cases):
    """Split out 1.x rows truly replaced by loaded `supersedes` rows.

    A row supersedes its target only when both are loaded together, use
    the same mode and key sequence, produce different text, and the
    replacement runs in the default context. Context-specific probe rows
    (for example a code-table, password-field, private-dictionary or
    surface case) coexist with the default 1.x row instead of hiding it.
    Running `cases-1x.jsonl` alone still executes the original 1.3.8
    record.
    """
    by_id = {case["id"]: case for case, _lineno in cases if not _is_pending(case)}

    def default_context(case: dict) -> bool:
        return all(
            field not in case or case[field] is None
            for field in ("surface", "private_dict", "expect_state")
        )

    superseded_ids = set()
    for replacement, _lineno in cases:
        if _is_pending(replacement) or not replacement.get("supersedes"):
            continue
        target = by_id.get(replacement["supersedes"])
        if target is None or not default_context(replacement):
            continue
        same_input = (
            replacement["mode"] == target["mode"]
            and _keys_tuple(replacement["keys"]) == _keys_tuple(target["keys"])
        )
        if same_input and replacement["expect_text"] != target["expect_text"]:
            superseded_ids.add(target["id"])

    executable, superseded = [], []
    for item in cases:
        case, _lineno = item
        if not _is_pending(case) and case["id"] in superseded_ids:
            superseded.append(item)
        else:
            executable.append(item)
    return executable, superseded


def _load_record_index() -> dict:
    """Map (mode, keys) -> list of (id, expect_text) for 1.x normative rows."""
    if not RECORD_PATH.is_file():
        return {}
    index = {}
    for case, _lineno in load_cases(RECORD_PATH):
        if _is_pending(case):
            continue
        key = (_keys_tuple(case["keys"]), case["mode"])
        index.setdefault(key, []).append((case["id"], case["expect_text"]))
    return index


def check_supersedes(path: Path, cases, record_index: dict) -> None:
    """Fail when a 2.0 row contradicts a 1.x row without supersedes."""
    if path.resolve() == RECORD_PATH.resolve():
        return
    for case, lineno in cases:
        if _is_pending(case):
            continue
        key = (_keys_tuple(case["keys"]), case["mode"])
        rivals = record_index.get(key) or []
        conflicting = [
            (record_id, record_expect)
            for record_id, record_expect in rivals
            if case["expect_text"] != record_expect
        ]
        supersedes = case.get("supersedes")
        allowed = {record_id for record_id, _ in conflicting}
        if supersedes is not None and supersedes not in allowed:
            raise ShapeError(
                f"{path}:{lineno}: stale/invalid supersedes {supersedes!r} "
                "(the row must conflict with that 1.x row on the same "
                "mode and key sequence)"
            )
        if not conflicting:
            continue
        if supersedes not in allowed:
            record_id = conflicting[0][0]
            raise ShapeError(
                f"{path}:{lineno}: undeclared contradiction of 1.x row "
                f"{record_id!r} (different expect_text; set supersedes to a "
                f"conflicting 1.x id among {sorted(allowed)})"
            )


def engine_payload(case: dict) -> dict:
    """Fields sent to the engine for one case (line protocol)."""
    payload = {
        "id": case["id"],
        "mode": case["mode"],
        "keys": case["keys"],
    }
    for optional in ("surface", "private_dict", "expect_state", "context"):
        if optional in case:
            payload[optional] = case[optional]
    return payload


def normalize_expected(case: dict) -> str:
    """Corpus encoding pin: a multiline host reads an Enter back
    as CRLF, while the engine contract (telex-bound-enter) emits CR.
    Normalize the host readback at the encoding layer only when the
    case actually sends {ENTER}; the expansion text still must match
    byte-for-byte."""
    expected = case["expect_text"]
    if "{ENTER}" in case["keys"]:
        expected = expected.replace("\r\n", "\r")
    return expected


def run_engine(engine: str, cases) -> int:
    """Drive --engine line protocol. Returns process-level exit code."""
    cases, superseded_cases = partition_executable_cases(cases)
    cmd = [engine]
    if engine.endswith(".py"):
        cmd = [sys.executable, engine]
    proc = subprocess.Popen(
        cmd,
        stdin=subprocess.PIPE,
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
        text=True,
        encoding="utf-8",
        bufsize=1,
    )
    assert proc.stdin is not None and proc.stdout is not None
    mismatches = 0
    executed = 0
    try:
        for case, _lineno in cases:
            if _is_pending(case):
                continue
            executed += 1
            line = json.dumps(engine_payload(case), ensure_ascii=False) + "\n"
            proc.stdin.write(line)
            proc.stdin.flush()
            out = proc.stdout.readline()
            if out == "":
                err = (proc.stderr.read() if proc.stderr else "") or ""
                print(
                    f"ENGINE EOF on case {case['id']!r}: {err.strip()}",
                    file=sys.stderr,
                )
                return 1
            produced = out.rstrip("\n")
            # Allow JSON {"id","text"} or bare text line.
            if produced.startswith("{"):
                try:
                    obj = json.loads(produced)
                    produced = obj.get("text", produced)
                except json.JSONDecodeError:
                    pass
            expected = normalize_expected(case)
            if produced != expected:
                mismatches += 1
                print(
                    f"MISMATCH {case['id']}: "
                    f"expected={expected!r} got={produced!r}"
                )
    finally:
        try:
            proc.stdin.close()
        except OSError:
            pass
        try:
            proc.wait(timeout=5)
        except subprocess.TimeoutExpired:
            proc.kill()
            proc.wait()
    print(
        f"engine executed {executed} cases, {mismatches} mismatches, "
        f"{len(superseded_cases)} superseded"
    )
    return 1 if mismatches else 0


def parse_args(argv):
    args = list(argv[1:])
    allow_empty = "--allow-empty-frame" in args
    if allow_empty:
        args.remove("--allow-empty-frame")
    engine = None
    if "--engine" in args:
        i = args.index("--engine")
        if i + 1 >= len(args):
            raise SystemExit("usage: checker.py [--engine <exe>] [jsonl...]")
        engine = args[i + 1]
        del args[i : i + 2]
    paths = [Path(p) for p in args] or sorted(
        p for p in CORPUS_DIR.glob("*.jsonl")
        if p.name != "legacy-registry-map.jsonl"
    )
    return allow_empty, engine, paths


def main(argv):
    try:
        allow_empty, engine, paths = parse_args(argv)
    except SystemExit as exc:
        print(str(exc), file=sys.stderr)
        return 2

    try:
        record_index = _load_record_index()
        seen, pending, backed = {}, 0, 0
        all_cases = []
        for path in paths:
            cases = load_cases(path)
            check_supersedes(path, cases, record_index)
            for case, lineno in cases:
                if case["id"] in seen:
                    raise ShapeError(
                        f"{path}:{lineno}: duplicate case id {case['id']!r} "
                        f"(first at {seen[case['id']]})"
                    )
                seen[case["id"]] = f"{path}:{lineno}"
                if _is_pending(case):
                    pending += 1
                else:
                    backed += 1
            print(f"{path.name}: {len(cases)} cases, shape OK")
            all_cases.extend(cases)
    except ShapeError as exc:
        print(f"FAIL: {exc}", file=sys.stderr)
        return 1
    except (json.JSONDecodeError, OSError, ValueError) as exc:
        print(f"FAIL: {exc}", file=sys.stderr)
        return 1

    total = pending + backed
    print(f"total {total} cases: {backed} evidence-backed, {pending} evidence-pending")
    if total == 0 and not allow_empty:
        print(
            "FAIL: zero cases; empty corpus is not green "
            "(pass --allow-empty-frame only for an intentional empty frame)",
            file=sys.stderr,
        )
        return 2

    if engine:
        return run_engine(engine, all_cases)

    print("engine execution not requested; green proves shape + evidence discipline only")
    return 0


if __name__ == "__main__":
    raise SystemExit(main(sys.argv))
