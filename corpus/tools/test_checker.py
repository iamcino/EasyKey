#!/usr/bin/env python3
"""Unit tests for corpus checker semantics."""
from __future__ import annotations

import sys
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
import checker  # noqa: E402


def case(
    case_id: str,
    supersedes: str | None = None,
    keys: list[str] | None = None,
    expect_state: dict | None = None,
    expect_text: str = "a",
) -> dict:
    out = {
        "id": case_id,
        "mode": "telex",
        "keys": ["a"] if keys is None else keys,
        "expect_text": expect_text,
        "source": "decision:test",
        "covers": "checker test",
    }
    if supersedes is not None:
        out["supersedes"] = supersedes
    if expect_state is not None:
        out["expect_state"] = expect_state
    return out


class SupersedesShapeTests(unittest.TestCase):
    def record_index(self) -> dict:
        return {
            (("a",), "telex"): [("telex-old", "a")],
        }

    def test_supersedes_must_name_a_conflicting_record_row(self):
        replacement = case("telex-new", "telex-old", keys=["b"], expect_text="b")
        with self.assertRaisesRegex(checker.ShapeError, "stale/invalid supersedes"):
            checker.check_supersedes(
                Path("cases-2x.jsonl"), [(replacement, 1)], self.record_index()
            )

    def test_same_expectation_supersedes_fails_shape(self):
        replacement = case("telex-new", "telex-old")
        with self.assertRaisesRegex(checker.ShapeError, "stale/invalid supersedes"):
            checker.check_supersedes(
                Path("cases-2x.jsonl"), [(replacement, 1)], self.record_index()
            )

    def test_conflicting_supersedes_passes_shape(self):
        replacement = case("telex-new", "telex-old", expect_text="b")
        checker.check_supersedes(Path("cases-2x.jsonl"), [(replacement, 1)], self.record_index())


class SupersedesExecutionTests(unittest.TestCase):
    def test_superseded_record_row_is_not_executed_when_replacement_loaded(self):
        rows = [(case("telex-old"), 1), (case("telex-new", "telex-old", expect_text="b"), 2)]
        executable, superseded = checker.partition_executable_cases(rows)
        self.assertEqual([c["id"] for c, _ in executable], ["telex-new"])
        self.assertEqual([c["id"] for c, _ in superseded], ["telex-old"])

    def test_record_only_still_executes_the_row(self):
        rows = [(case("telex-old"), 1)]
        executable, superseded = checker.partition_executable_cases(rows)
        self.assertEqual([c["id"] for c, _ in executable], ["telex-old"])
        self.assertEqual(superseded, [])

    def test_unrelated_rows_are_not_skipped(self):
        rows = [
            (case("telex-old"), 1),
            (case("telex-other"), 2),
            (case("telex-new", "telex-old", expect_text="b"), 3),
        ]
        executable, superseded = checker.partition_executable_cases(rows)
        self.assertEqual([c["id"] for c, _ in executable], ["telex-other", "telex-new"])
        self.assertEqual([c["id"] for c, _ in superseded], ["telex-old"])

    def test_context_specific_row_does_not_supersede_default_rea(self):
        rows = [
            (case("telex-old"), 1),
            (
                case(
                    "telex-new",
                    "telex-old",
                    expect_state={"vCodeTable": "3"},
                    expect_text="b",
                ),
                2,
            ),
        ]
        executable, superseded = checker.partition_executable_cases(rows)
        self.assertEqual([c["id"] for c, _ in executable], ["telex-old", "telex-new"])
        self.assertEqual(superseded, [])

    def test_different_keys_do_not_supersede_the_target(self):
        rows = [
            (case("telex-old"), 1),
            (case("telex-new", "telex-old", keys=["b"], expect_text="b"), 2),
        ]
        executable, superseded = checker.partition_executable_cases(rows)
        self.assertEqual([c["id"] for c, _ in executable], ["telex-old", "telex-new"])
        self.assertEqual(superseded, [])

    def test_same_expectation_is_not_a_behavior_supersession(self):
        rows = [(case("telex-old"), 1), (case("telex-new", "telex-old"), 2)]
        executable, superseded = checker.partition_executable_cases(rows)
        self.assertEqual([c["id"] for c, _ in executable], ["telex-old", "telex-new"])
        self.assertEqual(superseded, [])


if __name__ == "__main__":
    unittest.main()
