#!/usr/bin/env python3
"""Unit tests for tools/junk-guard.py.

Negative cases: every junk class must be refused, at any depth and in
any case variant. Positive cases: product paths that merely resemble
junk must pass. One integration case runs the guard in a throwaway git
repository with a tracked junk file and expects exit 1.
"""

import importlib.util
import os
import subprocess
import sys
import tempfile
import unittest

HERE = os.path.dirname(os.path.abspath(__file__))
SPEC = importlib.util.spec_from_file_location(
    "junk_guard", os.path.join(HERE, "junk-guard.py"))
junk_guard = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(junk_guard)


class TestJunkReasonRefuses(unittest.TestCase):
    def assertJunk(self, path):
        self.assertIsNotNone(junk_guard.junk_reason(path), path)

    def test_agent_state_dirs_any_depth(self):
        for path in (".agents/state.json",
                     ".claude/settings.json",
                     "docs/.agents/notes.md",
                     "Sources/.claude/cache/x.bin",
                     ".Claude/settings.json",
                     ".AGENTS/state.json"):
            self.assertJunk(path)

    def test_note_for_agent_any_depth(self):
        for path in ("note_for_agent.md",
                     "note_for_agents.md",
                     "note_for_agent-2.txt",
                     "docs/note_for_agents-final.md",
                     "NOTE_FOR_AGENT.MD"):
            self.assertJunk(path)

    def test_root_scratch_notes_case_insensitive(self):
        for path in ("feature-spec.md",
                     "seat-census.md",
                     "release-notes.md",
                     "idea-scratch.md",
                     "probe-tmp.md",
                     "Feature-SPEC.MD",
                     "SEAT-Census.Md"):
            self.assertJunk(path)

    def test_preexisting_patterns_still_refused(self):
        for path in ("build.log", "review-artifacts/report.txt",
                     "dist/EasyKey.zip"):
            self.assertJunk(path)


class TestJunkReasonAllows(unittest.TestCase):
    def assertClean(self, path):
        self.assertIsNone(junk_guard.junk_reason(path), path)

    def test_product_paths(self):
        for path in ("README.md",
                     "CHANGELOG.md",
                     "docs/spec.md",
                     "docs/feature-spec.md",
                     "docs/seat-census.md",
                     "docs/release-notes.md",
                     "agents/README.md",
                     ".agent/config.json",
                     "note_for_human.md",
                     "docs/note_for_reviewers.md",
                     "spec.md",
                     "notes.md",
                     "feature-spec.md.txt",
                     "Sources/EasyKey/main.cpp"):
            self.assertClean(path)


class TestGuardInRepo(unittest.TestCase):
    def run_guard(self, cwd):
        return subprocess.run(
            [sys.executable, os.path.join(HERE, "junk-guard.py")],
            cwd=cwd, stdout=subprocess.PIPE, stderr=subprocess.PIPE,
            text=True)

    def test_tracked_junk_exits_1_clean_exits_0(self):
        with tempfile.TemporaryDirectory(prefix="junk-guard-") as tmp:
            subprocess.run(["git", "init", "-q", "-b", "master"], cwd=tmp,
                           check=True)
            with open(os.path.join(tmp, "README.md"), "w") as fh:
                fh.write("clean\n")
            subprocess.run(["git", "add", "README.md"], cwd=tmp, check=True)
            self.assertEqual(self.run_guard(tmp).returncode, 0)

            os.makedirs(os.path.join(tmp, ".agents"))
            with open(os.path.join(tmp, ".agents", "state.json"), "w") as fh:
                fh.write("{}\n")
            subprocess.run(["git", "add", "-f", ".agents/state.json"],
                           cwd=tmp, check=True)
            proc = self.run_guard(tmp)
            self.assertEqual(proc.returncode, 1, proc.stdout)
            self.assertIn(".agents/state.json", proc.stdout)


if __name__ == "__main__":
    unittest.main()
