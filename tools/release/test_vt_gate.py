import io
import json
import os
from pathlib import Path
import sys
import tempfile
import unittest
from unittest.mock import patch

ROOT = Path(__file__).resolve().parents[2]
if str(ROOT) not in sys.path:
    sys.path.insert(0, str(ROOT))

from tools.virustotal import gate

SHA = "a" * 64


def payload(status="completed", malicious=0, suspicious=0, sha=SHA, version="1.2.7",
            stats=True):
    entry = {"sha256": sha, "link": "https://example.invalid/vt", "status": status}
    if stats:
        entry["stats"] = {"malicious": malicious}
        if suspicious is not None:
            entry["stats"]["suspicious"] = suspicious
    return {"version": version, "results": {"EasyKey.exe": entry}}


class ValidateReportTests(unittest.TestCase):
    def test_clean_report_passes(self):
        self.assertEqual(gate.validate_report(payload(), SHA, "1.2.7"), [])

    def test_missing_or_skipped_scan_fails(self):
        for report in [
            None,
            {},
            {"version": "1.2.7", "results": {}},
            {"status": "skipped", "reason": "no VT_API_KEY"},
        ]:
            with self.subTest(report=report):
                self.assertTrue(gate.validate_report(report, SHA, "1.2.7"))

    def test_not_completed_fails(self):
        for status in ("skipped", "pending", "submit_failed", None):
            with self.subTest(status=status):
                errors = gate.validate_report(payload(status=status), SHA, "1.2.7")
                self.assertTrue(any("not 'completed'" in e for e in errors), errors)

    def test_malicious_nonzero_fails(self):
        for count in (1, 3, 70):
            with self.subTest(count=count):
                errors = gate.validate_report(payload(malicious=count), SHA, "1.2.7")
                self.assertTrue(any("malicious count" in e for e in errors), errors)

    def test_missing_or_non_integer_malicious_fails(self):
        for value in (None, "0", True, -1):
            with self.subTest(value=value):
                errors = gate.validate_report(payload(malicious=value), SHA, "1.2.7")
                self.assertTrue(any("malicious count" in e for e in errors), errors)

    def test_suspicious_nonzero_fails(self):
        errors = gate.validate_report(payload(suspicious=2), SHA, "1.2.7")
        self.assertTrue(any("suspicious count" in e for e in errors), errors)

    def test_missing_stats_fails(self):
        errors = gate.validate_report(payload(stats=False), SHA, "1.2.7")
        self.assertTrue(any("no analysis stats" in e for e in errors), errors)

    def test_sha_and_version_mismatch_fail(self):
        errors = gate.validate_report(payload(), "b" * 64, "1.2.7")
        self.assertTrue(any("does not match released executable" in e for e in errors), errors)
        errors = gate.validate_report(payload(), SHA, "9.9.9")
        self.assertTrue(any("report version" in e for e in errors), errors)


class KeyTests(unittest.TestCase):
    def test_missing_or_empty_key_blocks(self):
        for value in (None, "", "   "):
            env = {} if value is None else {"VT_API_KEY": value}
            with self.subTest(value=value), patch.dict(os.environ, env, clear=True):
                self.assertIsNotNone(gate.key_error())

    def test_non_empty_key_passes(self):
        with patch.dict(os.environ, {"VT_API_KEY": "x"}, clear=True):
            self.assertIsNone(gate.key_error())


class MainTests(unittest.TestCase):
    def _write(self, directory, report):
        path = Path(directory) / "vt.json"
        path.write_text(json.dumps(report), encoding="utf-8")
        return path

    def test_negative_empty_secret_blocked_before_publish(self):
        with tempfile.TemporaryDirectory() as td:
            report = self._write(td, payload())
            with patch.dict(os.environ, {"VT_API_KEY": ""}, clear=True), \
                 patch("sys.stdout", new=io.StringIO()) as out:
                rc = gate.main([str(report), "--version", "1.2.7", "--require-key"])
            self.assertEqual(rc, 1)
            self.assertIn("VT_API_KEY", out.getvalue())

    def test_skipped_evidence_blocked_before_publish(self):
        with tempfile.TemporaryDirectory() as td:
            report = self._write(td, {"status": "skipped", "reason": "no VT_API_KEY"})
            with patch.dict(os.environ, {"VT_API_KEY": "x"}, clear=True), \
                 patch("sys.stdout", new=io.StringIO()) as out:
                rc = gate.main([str(report), "--version", "1.2.7", "--require-key"])
            self.assertEqual(rc, 1)
            self.assertIn("no results", out.getvalue())

    def test_clean_report_and_key_pass_with_exe_hash(self):
        with tempfile.TemporaryDirectory() as td:
            report = self._write(td, payload())
            exe = Path(td) / "EasyKey.exe"
            exe.write_bytes(b"release executable")
            sha = gate.sha256_file(str(exe))
            report = self._write(td, payload(sha=sha))
            with patch.dict(os.environ, {"VT_API_KEY": "x"}, clear=True), \
                 patch("sys.stdout", new=io.StringIO()) as out:
                rc = gate.main([str(report), "--exe", str(exe), "--version", "1.2.7",
                                "--require-key"])
            self.assertEqual(rc, 0)
            self.assertIn("PASS", out.getvalue())


if __name__ == "__main__":
    unittest.main()
