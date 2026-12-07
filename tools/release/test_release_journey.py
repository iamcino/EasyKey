import json
from pathlib import Path
import tempfile
from types import SimpleNamespace
import unittest
from unittest.mock import patch
import release

class JourneyDriverTests(unittest.TestCase):
    def invoke(self, rc, payload=None):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            expected = 'a' * 64
            driver = SimpleNamespace(version='1.2.7', state={'steps':[
                {'name':'wait-github','data':{'github_exe_sha256':expected}}]})
            verdict = {'verdict':'pass','exit_code':0,'old_pid':10,'new_pid':11,
                       'exe_sha256':expected,'events_path':'events.jsonl'}
            if payload:
                verdict.update(payload)
            # Plant stale evidence to prove it is removed before invocation.
            (root / '.journey-verdict.json').write_text('{}', encoding='utf-8')
            def execute(args, **kwargs):
                self.assertFalse((root / '.journey-verdict.json').exists())
                self.assertIn('--from-version', args)
                self.assertIn('--to-version', args)
                self.assertIn('--expected-sha256', args)
                self.assertIn('--json-out', args)
                if rc == 0:
                    (root / '.journey-verdict.json').write_text(json.dumps(verdict), encoding='utf-8')
                return rc, 'test result', ''
            with patch.object(release, 'RELEASE_DIR', root), patch.object(release, 'run_subprocess', side_effect=execute):
                return release.step_journey(driver)
    def test_journey_rc0_records_evidence(self):
        result = self.invoke(0)
        self.assertEqual(result['verdict'], 'pass')
        self.assertEqual(result['new_pid'], 11)
        self.assertEqual(result['events_path'], 'events.jsonl')
    def test_journey_rc2_rig_failure(self):
        with self.assertRaisesRegex(release.StepFailure, 'rig-failure: fix rig and resume'):
            self.invoke(2)
    def test_journey_rc1_product_failure(self):
        with self.assertRaisesRegex(release.StepFailure, 'product-failure: halt before report'):
            self.invoke(1)
    def test_journey_rejects_dry_run_or_wrong_hash(self):
        for payload in [{'verdict':'dry-run'}, {'exe_sha256':'b'*64}, {'old_pid':11}]:
            with self.assertRaises(release.StepFailure):
                self.invoke(0, payload)

if __name__ == '__main__':
    unittest.main()
