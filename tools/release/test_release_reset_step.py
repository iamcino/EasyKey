import json
from pathlib import Path
import tempfile
from types import SimpleNamespace
import unittest
from unittest.mock import patch

import release


class ResetStepTests(unittest.TestCase):
    def _state_file(self, tmp):
        return Path(tmp) / 'state.json'

    def _make_state(self, path, statuses=None):
        if statuses is None:
            statuses = {name: 'done' for name in release.STEP_NAMES}
        steps = [{'name': name, 'status': statuses.get(name, 'pending'),
                  'started_at': None, 'finished_at': None, 'data': {}, 'error': None}
                 for name in release.STEP_NAMES]
        # mark journey failed for reset test
        path.write_bytes(json.dumps({'version': '1.2.7', 'steps': steps}).encode('utf-8'))

    def test_reset_step_records_reason_and_flips_failed_journey_to_pending(self):
        with tempfile.TemporaryDirectory() as tmp:
            sf = self._state_file(tmp)
            steps = [{'name': n, 'status': 'done', 'started_at': None,
                      'finished_at': None, 'data': {}, 'error': None}
                     for n in release.STEP_NAMES]
            js = release.find_step if False else None
            for s in steps:
                if s['name'] == 'journey':
                    s['status'] = 'failed'
                    s['error'] = 'journey: product-failure: halt before report'
            sf.write_bytes(json.dumps({'version': '1.2.7', 'steps': steps}).encode('utf-8'))
            with patch.object(release, 'STATE_FILE', sf), \
                 patch.object(release.sys, 'argv', ['release.py', 'reset-step', 'journey', '--reason', 'fix forward']):
                with self.assertRaises(SystemExit) as caught:
                    release.main()
            self.assertEqual(caught.exception.code, 0)
            state = json.loads(sf.read_text(encoding='utf-8'))
            j = release.find_step(state, 'journey')
            self.assertEqual(j['status'], 'pending')
            self.assertEqual(j['error'], None)
            self.assertTrue(len(state.get('reset_log', [])) >= 1)
            entry = state['reset_log'][-1]
            self.assertEqual(entry['step'], 'journey')
            self.assertEqual(entry['reason'], 'fix forward')
            self.assertEqual(entry['previous_status'], 'failed')
            self.assertIn('timestamp', entry)

    def test_reset_step_refuses_unknown_step(self):
        with tempfile.TemporaryDirectory() as tmp:
            sf = self._state_file(tmp)
            sf.write_bytes(json.dumps({'version': '1.2.7', 'steps': []}).encode('utf-8'))
            with patch.object(release, 'STATE_FILE', sf), \
                 patch.object(release.sys, 'argv', ['release.py', 'reset-step', 'nope', '--reason', 'x']):
                with self.assertRaises(SystemExit) as caught:
                    release.main()
            self.assertNotEqual(caught.exception.code, 0)

    def test_reset_done_step_without_force_refuses(self):
        with tempfile.TemporaryDirectory() as tmp:
            sf = self._state_file(tmp)
            steps = [{'name': n, 'status': 'done', 'started_at': None,
                      'finished_at': None, 'data': {}, 'error': None}
                     for n in release.STEP_NAMES]
            sf.write_bytes(json.dumps({'version': '1.2.7', 'steps': steps}).encode('utf-8'))
            with patch.object(release, 'STATE_FILE', sf), \
                 patch.object(release.sys, 'argv', ['release.py', 'reset-step', 'preflight', '--reason', 'x']):
                with self.assertRaises(SystemExit) as caught:
                    release.main()
            self.assertNotEqual(caught.exception.code, 0)

    def test_reset_done_step_with_force_records(self):
        with tempfile.TemporaryDirectory() as tmp:
            sf = self._state_file(tmp)
            steps = [{'name': n, 'status': 'done', 'started_at': None,
                      'finished_at': None, 'data': {}, 'error': None}
                     for n in release.STEP_NAMES]
            sf.write_bytes(json.dumps({'version': '1.2.7', 'steps': steps}).encode('utf-8'))
            with patch.object(release, 'STATE_FILE', sf), \
                 patch.object(release.sys, 'argv', ['release.py', 'reset-step', 'preflight', '--reason', 'x', '--force-done']):
                with self.assertRaises(SystemExit) as caught:
                    release.main()
            self.assertEqual(caught.exception.code, 0)
            state = json.loads(sf.read_text(encoding='utf-8'))
            self.assertEqual(release.find_step(state, 'preflight')['status'], 'pending')
            self.assertTrue(state['reset_log'][-1].get('force_done'))

    def test_resume_without_reset_still_refuses_0442_shaped_recorded_state(self):
        # product-failure journey stays terminal
        with tempfile.TemporaryDirectory() as tmp:
            sf = Path(tmp) / 'state.json'
            steps = [{'name': n, 'status': 'done', 'started_at': None,
                      'finished_at': None, 'data': {}, 'error': None}
                     for n in release.STEP_NAMES]
            for s in steps:
                if s['name'] == 'journey':
                    s['status'] = 'failed'
                    s['error'] = 'journey: product-failure: halt before report'
            sf.write_bytes(json.dumps({'version': '1.2.7', 'steps': steps}).encode('utf-8'))
            with patch.object(release, 'STATE_FILE', sf), \
                 patch.object(release.sys, 'argv', ['release.py', 'resume']):
                with self.assertRaises(SystemExit) as caught:
                    release.main()
            self.assertNotEqual(caught.exception.code, 0)

    def test_resume_after_reset_step_journey_reruns_journey_step(self):
        with tempfile.TemporaryDirectory() as tmp:
            sf = Path(tmp) / 'state.json'
            steps = [{'name': n, 'status': 'done', 'started_at': None,
                      'finished_at': None, 'data': {}, 'error': None}
                     for n in release.STEP_NAMES]
            for s in steps:
                if s['name'] == 'journey':
                    s['status'] = 'failed'
                    s['error'] = 'journey: rig-failure: fix rig and resume'
            sf.write_bytes(json.dumps({'version': '1.2.7', 'steps': steps}).encode('utf-8'))
            # reset journey
            with patch.object(release, 'STATE_FILE', sf), \
                 patch.object(release.sys, 'argv', ['release.py', 'reset-step', 'journey', '--reason', 'rig fixed']):
                with self.assertRaises(SystemExit):
                    release.main()
            # now resume with fakes
            calls = []
            def execute(name):
                def run(driver):
                    calls.append(name)
                    return {}
                return run
            with patch.object(release, 'STATE_FILE', sf), \
                 patch.object(release, 'gitlab_pat', return_value='fixture'), \
                 patch.object(release, 'REVERIFY', {k: (lambda d: True) for k in release.STEP_NAMES}), \
                 patch.object(release, 'STEP_FUNCS', {k: execute(k) for k in release.STEP_NAMES}), \
                 patch.object(release.sys, 'argv', ['release.py', 'resume']):
                with self.assertRaises(SystemExit) as caught:
                    release.main()
            self.assertEqual(caught.exception.code, 0)
            self.assertIn('journey', calls)


if __name__ == '__main__':
    unittest.main()
