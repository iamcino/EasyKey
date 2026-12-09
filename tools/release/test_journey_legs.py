"""Journey leg classifier: FULL/CORE scope selection (Cino 2026-12-09).

Mandatory cases from the package spec: an installer diff fires FULL, a
Settings diff fires CORE, and a scope failure fails closed to FULL.
"""
import subprocess
import unittest
from pathlib import Path

import journey_legs
from journey_legs import classify_paths, classify_refs, legs_for

REPO = Path(__file__).resolve().parents[2]

# The real 1.3.1 -> 1.3.2 diff (2b93758..11a7424), recorded 2026-12-09.
SETTINGS_DIFF = [
    'CHANGELOG.en.md',
    'CHANGELOG.md',
    'Sources/EasyKey/app-core/SettingsGroupState.h',
    'Sources/EasyKey/tests/SettingsGroupStateTests.cpp',
    'Sources/EasyKey/win32/EasyKey/EasyKey/AppDelegate.cpp',
    'Sources/EasyKey/win32/EasyKey/EasyKey/EasyKey.rc',
    'Sources/EasyKey/win32/EasyKey/EasyKey/SettingsWindow.cpp',
    'docs/DESIGN.en.md',
    'docs/DESIGN.md',
    'version.json',
]


class ClassifyPathsTests(unittest.TestCase):
    def test_updater_diff_fires_full(self):
        result = classify_paths(['Sources/EasyKey/win32/EasyKey/EasyKey/Updater.cpp'])
        self.assertEqual(result['scope'], 'FULL')
        self.assertEqual(result['hits'][0]['pattern'], 'updater-surface')

    def test_installer_diff_fires_full(self):
        for path in ('tools/installer/setup.nsi',
                     'Sources/EasyKey/win32/EasyKey/EasyKey/Uninstall.cpp',
                     'packaging/windows/setup.iss'):
            with self.subTest(path=path):
                self.assertEqual(classify_paths([path])['scope'], 'FULL')

    def test_updater_test_diff_fires_full(self):
        result = classify_paths(['Sources/EasyKey/tests/UpdateSignatureTests.cpp'])
        self.assertEqual(result['scope'], 'FULL')

    def test_settings_diff_is_core(self):
        result = classify_paths(SETTINGS_DIFF)
        self.assertEqual(result['scope'], 'CORE')
        self.assertEqual(result['hits'], [])

    def test_mixed_diff_with_one_full_hit_is_full(self):
        result = classify_paths(SETTINGS_DIFF + ['.gitlab-ci.yml'])
        self.assertEqual(result['scope'], 'FULL')

    def test_empty_diff_fails_closed_to_full(self):
        result = classify_paths([])
        self.assertEqual(result['scope'], 'FULL')
        self.assertIn('scope-error', result['reason'])


class ClassifyRefsTests(unittest.TestCase):
    def test_git_failure_fails_closed_to_full(self):
        def runner(*args, **kwargs):
            return subprocess.CompletedProcess(args, 128, '', 'fatal: bad revision')
        result = classify_refs('nope', 'alsono', runner=runner)
        self.assertEqual(result['scope'], 'FULL')
        self.assertIn('scope-error', result['reason'])

    def test_git_spawn_failure_fails_closed_to_full(self):
        def runner(*args, **kwargs):
            raise OSError('git not found')
        result = classify_refs('a', 'b', runner=runner)
        self.assertEqual(result['scope'], 'FULL')
        self.assertIn('scope-error', result['reason'])

    def test_real_131_to_132_diff_is_core(self):
        # Integration against the real repo history (dry-classify
        # evidence for the 1.3.2 release): no installer, uninstaller or
        # updater path appears, so the scope must come back CORE.
        result = classify_refs('2b937584393c9e9c4ef4ab92190a20d064ab2333',
                               '11a7424eda2481954153ab3c7acaad3459f56978',
                               cwd=REPO)
        if 'scope-error' in result['reason']:
            self.skipTest('release refs not present in this checkout')
        self.assertEqual(result['scope'], 'CORE')
        self.assertEqual(
            sorted(result['paths']),
            sorted(SETTINGS_DIFF))


class LegsTests(unittest.TestCase):
    def test_core_skips_uninstall_with_named_reason(self):
        legs = legs_for('CORE')
        self.assertNotIn('uninstall-check', legs['steps'])
        self.assertEqual(len(legs['skipped']), 1)
        self.assertEqual(legs['skipped'][0]['step'], 'uninstall-check')
        self.assertIn('core-scope', legs['skipped'][0]['reason'])

    def test_full_runs_every_step(self):
        legs = legs_for('FULL')
        self.assertEqual(legs['steps'], list(journey_legs.ALL_STEPS))
        self.assertEqual(legs['skipped'], [])

    def test_steps_match_journey_module(self):
        import journey
        self.assertEqual(tuple(journey.STEPS), journey_legs.ALL_STEPS)


if __name__ == '__main__':
    unittest.main()
