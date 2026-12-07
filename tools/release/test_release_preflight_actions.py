import copy
import json
from pathlib import Path
import tempfile
from types import SimpleNamespace
import unittest
from unittest.mock import patch

import release


class PreflightActionsTests(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        self.root = Path(self.tmp.name)
        self.path = self.root / 'templates' / 'light' / 'manifest.json'
        self.path.parent.mkdir(parents=True)
        self.actions = {key: [{'window_class': 'EasyKey'},
                              {'click': [10, 20], 'button': 'right', 'wait': 0}]
                        for key in release.REQUIRED_ACTIONS}

    def validate(self, actions):
        self.path.write_bytes(json.dumps({'actions': actions}).encode('utf-8'))
        release.validate_manifest_actions(self.path)

    def test_empty_actions_names_all_keys(self):
        with self.assertRaises(release.StepFailure) as caught:
            self.validate({})
        self.assertEqual(caught.exception.step, 'preflight')
        for key in release.REQUIRED_ACTIONS:
            self.assertIn(key, str(caught.exception))
        self.assertIn('tools/release/README.md', str(caught.exception))

    def test_each_missing_key(self):
        for key in release.REQUIRED_ACTIONS:
            with self.subTest(key=key):
                actions = copy.deepcopy(self.actions)
                del actions[key]
                with self.assertRaisesRegex(release.StepFailure, key):
                    self.validate(actions)

    def test_malformed_steps_name_key(self):
        for bad in [[], {}, [None], [{}], [{'button': 'right'}],
                    [{'click': [1]}], [{'click': ['1', 2]}],
                    [{'window_class': ''}], [{'window_class': None}],
                    [{'click': [1, 2], 'button': ''}],
                    [{'click': [1, 2], 'wait': ''}],
                    [{'click': [1, 2], 'wait': -1}]]:
            with self.subTest(bad=bad):
                actions = copy.deepcopy(self.actions)
                actions['uninstall'] = bad
                with self.assertRaisesRegex(release.StepFailure, 'uninstall'):
                    self.validate(actions)

    def test_complete_fixture_passes(self):
        self.validate(self.actions)

    def test_invalid_manifest_fails_closed(self):
        for raw in [b'{', b'[]', b'{"actions": []}', b'\xff']:
            with self.subTest(raw=raw):
                self.path.write_bytes(raw)
                with self.assertRaises(release.StepFailure):
                    release.validate_manifest_actions(self.path)

    def test_preflight_blocks_before_network_or_publish(self):
        self.path.write_bytes(b'{"actions": {}}')
        with patch.object(release, 'RELEASE_DIR', self.root), \
             patch.object(release, 'check_drill_freshness', return_value=(True, 'fixture')), \
             patch.object(release, 'run_subprocess', return_value=(0, 'OK', '')) as run, \
             patch.object(release, 'gl_master_sha') as gitlab:
            with self.assertRaisesRegex(release.StepFailure, 'upgrade-trigger'):
                release.step_preflight(SimpleNamespace(pat='fixture', version='1.2.7'))
            self.assertEqual(run.call_count, 2)
            gitlab.assert_not_called()


class ResumeJourneyTests(unittest.TestCase):
    def invoke_resume(self, error, expected_calls):
        with tempfile.TemporaryDirectory() as tmp:
            state_file = Path(tmp) / 'state.json'
            steps = [{'name': key, 'status': 'done', 'data': {}}
                     for key in release.STEP_NAMES]
            steps[-2].update(status='failed', error=error)
            steps[-1]['status'] = 'pending'
            state_file.write_bytes(json.dumps({'version': '1.2.7', 'steps': steps}).encode('utf-8'))
            calls = []
            def execute(name):
                def run(driver):
                    calls.append(name)
                    return {}
                return run
            with patch.object(release, 'STATE_FILE', state_file), \
                 patch.object(release, 'gitlab_pat', return_value='fixture'), \
                 patch.object(release, 'REVERIFY', {key: lambda driver: True for key in release.STEP_NAMES}), \
                 patch.object(release, 'STEP_FUNCS', {key: execute(key) for key in release.STEP_NAMES}), \
                 patch.object(release.sys, 'argv', ['release.py', 'resume']), \
                 self.assertRaises(SystemExit) as caught:
                release.main()
            self.assertEqual(calls, expected_calls)
            return caught.exception.code, json.loads(state_file.read_bytes().decode('utf-8'))

    def test_resume_rc2_skips_completed_publish_steps(self):
        code, state = self.invoke_resume('journey: rig-failure: fix rig and resume', ['journey', 'report'])
        self.assertEqual(code, 0)
        self.assertTrue(all(step['status'] == 'done' for step in state['steps']))

    def test_resume_rc1_cannot_turn_product_failure_into_pass(self):
        code, state = self.invoke_resume('journey: product-failure: halt before report', [])
        self.assertEqual(code, 1)
        self.assertEqual(state['steps'][-2]['status'], 'failed')
        self.assertEqual(state['steps'][-1]['status'], 'pending')


if __name__ == '__main__':
    unittest.main()
