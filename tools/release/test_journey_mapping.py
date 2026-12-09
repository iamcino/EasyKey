"""Offline checks for the ruled shipped-row mapping and menu checkmarks."""
import hashlib
import json
import tempfile
import unittest
from pathlib import Path
from unittest.mock import Mock, patch
from journey_windows import WindowsJourney
import numpy as np
from PIL import Image
import journey_vision as vision
from journey_types import JourneyFailure

class ShippedRowTests(unittest.TestCase):
    def test_checkmark_states(self):
        frame = np.full((40, 80, 3), 245, dtype=np.uint8)
        roi = [2, 2, 12, 12]
        self.assertTrue(vision.verify_checkmark(frame, roi, False)['passed'])
        self.assertFalse(vision.verify_checkmark(frame, roi, True)['passed'])
        frame[5:10, 5:10] = 0
        self.assertTrue(vision.verify_checkmark(frame, roi, True)['passed'])
        self.assertFalse(vision.verify_checkmark(frame, roi, False)['passed'])

    def test_checkmark_invalid_roi_and_black_frame(self):
        for frame, roi, reason in [
            (np.full((20, 20, 3), 245, dtype=np.uint8), [19, 19, 4, 4], 'RIG_INVALID_ROI'),
            (np.zeros((20, 20, 3), dtype=np.uint8), [2, 2, 4, 4], 'RIG_NO_INPUT_DESKTOP')]:
            with self.assertRaises(JourneyFailure) as caught:
                vision.verify_checkmark(frame, roi, True)
            self.assertEqual(caught.exception.reason, reason)
            self.assertEqual(caught.exception.code, 2)

    def test_typing_mode_expectations(self):
        for mode in ('english', 'vietnamese', 'mixed'):
            expected = vision.expected_checkmarks(mode, 'telex')
            self.assertEqual(expected['tray-vietnamese.png'], mode == 'vietnamese')
            self.assertEqual(expected['tray-mixed.png'], mode == 'mixed')
            self.assertTrue(expected['tray-telex.png'])
        self.assertFalse(vision.expected_checkmarks('english', 'vni')['tray-telex.png'])
        with self.assertRaises(JourneyFailure):
            vision.expected_checkmarks('unknown', 'telex')

    def test_manifest_requires_shipped_names_and_spec_mapping(self):
        with tempfile.TemporaryDirectory() as tmp:
            directory = Path(tmp)
            names = ['tray-vietnamese.png', 'tray-mixed.png', 'tray-telex.png']
            entries = {}
            for i, name in enumerate(names):
                pixels = np.random.default_rng(i).integers(20, 240, (12, 90, 3), dtype=np.uint8)
                path = directory / name
                Image.fromarray(pixels).save(path)
                entries[name] = dict(roi=[20, i * 20, 90, 12],
                                     sha256=hashlib.sha256(path.read_bytes()).hexdigest(),
                                     rivals=[other for other in names if other != name])
                entries[name]['checkmark_roi'] = [2, i * 20, 12, 12]
            manifest = dict(geometry=[1280, 800, 96], source_version='1.2.6',
                            source_exe_sha256='a' * 64, templates=entries,
                            spec_mapping=vision.SPEC_MAPPING)
            path = directory / 'manifest.json'
            path.write_text(json.dumps(manifest), encoding='utf-8')
            loaded, templates = vision.load_templates(directory)
            self.assertEqual(set(templates), set(names))
            manifest['spec_mapping'] = {'tray-en': 'tray-en.png'}
            path.write_text(json.dumps(manifest), encoding='utf-8')
            with self.assertRaises(JourneyFailure):
                vision.load_templates(directory)

class UpdateConfirmTests(unittest.TestCase):
    def backend(self):
        backend = WindowsJourney.__new__(WindowsJourney)
        backend.manifest = {}
        backend.old_pid = 10
        backend.update_prompt_hwnd = None
        backend.update_prompt_class = None
        backend.update_prompt_observed = False
        backend.update_prompt_confirmed = False
        backend.foreground = Mock()
        backend.send_key = Mock()
        backend.shot = Mock()
        return backend

    def test_confirm_finds_prompt_and_sends_enter(self):
        backend = self.backend()
        backend._win32_window_matches = Mock(return_value=0x1234)
        backend._uia_window_matches = Mock(return_value=None)
        with patch('journey_windows.time.sleep'):
            backend.confirm_update(Path('.'))
        self.assertTrue(backend.update_prompt_observed)
        self.assertTrue(backend.update_prompt_confirmed)
        self.assertEqual(backend.update_prompt_hwnd, 0x1234)
        self.assertEqual(backend.update_prompt_class, 'EasyKeyFluentWindow')
        backend.foreground.assert_called_once_with(0x1234)
        backend.send_key.assert_called_once_with('enter')
        backend.shot.assert_called_once()

    def test_confirm_missing_prompt_is_rig_failure(self):
        backend = self.backend()
        backend._win32_window_matches = Mock(return_value=None)
        backend._uia_window_matches = Mock(return_value=None)
        ticks = iter([0.0, 0.0, 26.0])
        with patch('journey_windows.time.sleep'), \
             patch('journey_windows.time.monotonic', side_effect=lambda: next(ticks, 26.0)):
            with self.assertRaises(JourneyFailure) as caught:
                backend.confirm_update(Path('.'))
        self.assertEqual(caught.exception.code, 2)
        self.assertEqual(caught.exception.reason, 'update_prompt_not_found')
        self.assertFalse(backend.update_prompt_observed)

class TrayAdapterTests(unittest.TestCase):
    def test_surface_captures_and_checkmark_failure(self):
        for wrong_checkmark in (False, True):
            backend = WindowsJourney.__new__(WindowsJourney)
            backend.new_pid = 123
            backend.tray_state = ('english', 'telex')
            names = ['tray-vietnamese.png', 'tray-mixed.png', 'tray-telex.png']
            backend.manifest = {'templates': {name: dict(roi=[20, i * 20, 90, 12],
                checkmark_roi=[2, i * 20, 12, 12], rivals=[r for r in names if r != name])
                for i, name in enumerate(names)}}
            backend.templates = {name: object() for name in names}
            backend.actions = Mock()
            top, submenu = object(), object()
            backend.shot = Mock(side_effect=[(Path('03-tray-menu.png'), top),
                                             (Path('03-tray-input-method.png'), submenu)])
            checks = []
            def check(frame, roi, expected):
                checks.append(expected)
                return {'passed': not wrong_checkmark, 'expected': expected}
            with patch('journey_windows.vision.verify_label', return_value={'passed':True, 'score':1}) as label, \
                 patch('journey_windows.vision.verify_checkmark', side_effect=check):
                if wrong_checkmark:
                    with self.assertRaises(JourneyFailure) as caught:
                        backend._run_step('tray-label-checks', Path('.'))
                    self.assertEqual(caught.exception.reason, 'wrong_tray_checkmark')
                    self.assertEqual(caught.exception.code, 1)
                    backend.actions.assert_called_once_with('open-tray', Path('.'))
                else:
                    result = backend._run_step('tray-label-checks', Path('.'))
                    self.assertEqual(checks, [False, False, True])
                    self.assertIs(label.call_args_list[0].args[0], top)
                    self.assertIs(label.call_args_list[1].args[0], top)
                    self.assertIs(label.call_args_list[2].args[0], submenu)
                    self.assertEqual(result['screenshot'], Path('03-tray-menu.png'))
                    self.assertEqual([call.args[0] for call in backend.actions.call_args_list],
                                     ['open-tray', 'open-input-method', 'select-vietnamese-telex'])

if __name__ == '__main__':
    unittest.main()
