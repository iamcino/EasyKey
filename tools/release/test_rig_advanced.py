"""Rig fixes for the 1.3.3 Advanced expander and the vUiLanguage pin.

Named cases from spec-easykey-rig-advanced-2026-12-09:
- compact -> opens Advanced -> System reachable
- Advanced template missing -> rig-failure
- vUiLanguage mismatch -> pinned, or named rig failure when unpinnable
"""
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

import numpy as np

import journey_vision as vision
import journey_windows
from journey_types import JourneyFailure
from journey_windows import WindowsJourney, ensure_ui_language_pinned

TEMPLATES = Path(__file__).parent / 'templates' / 'light'
BUTTON_CENTER = (800, 341)
REMOVE_CENTER = (700, 300)


class UiLanguagePinTests(unittest.TestCase):
    def test_vuilanguage_mismatch_is_pinned(self):
        store = {'value': 1}
        writes = []

        def read():
            return store['value']

        def write(value):
            writes.append(value)
            store['value'] = value

        self.assertEqual(ensure_ui_language_pinned(read, write), 2)
        self.assertEqual(writes, [2])
        self.assertEqual(store['value'], 2)

    def test_vuilanguage_already_pinned_is_not_rewritten(self):
        writes = []
        self.assertEqual(
            ensure_ui_language_pinned(lambda: 2, writes.append), 2)
        self.assertEqual(writes, [])

    def test_vuilanguage_unpinnable_is_named_rig_failure(self):
        with self.assertRaises(JourneyFailure) as caught:
            ensure_ui_language_pinned(lambda: 1, lambda value: None)
        self.assertEqual(caught.exception.code, 2)
        self.assertEqual(caught.exception.reason, 'RIG_INVALID_TRAY_STATE')
        self.assertEqual(caught.exception.details['vUiLanguage'], 1)
        self.assertEqual(caught.exception.details['expected'], 2)

    def test_vuilanguage_unreadable_is_named_rig_failure(self):
        with self.assertRaises(JourneyFailure) as caught:
            ensure_ui_language_pinned(lambda: None, lambda value: None)
        self.assertEqual(caught.exception.reason, 'RIG_INVALID_TRAY_STATE')
        self.assertIn('vUiLanguage', caught.exception.details)


class FakeUser:
    def __init__(self, rect=(417, 235, 863, 508)):
        self.rect = rect

    def GetWindowRect(self, hwnd, ref):
        rect = ref._obj
        rect.left, rect.top, rect.right, rect.bottom = self.rect
        return True


def make_stub():
    journey = WindowsJourney.__new__(WindowsJourney)
    journey.new_pid = 4321
    journey.old_pid = None
    journey.user = FakeUser()
    journey.templates = {
        'advanced-button.png': np.zeros((20, 90, 3), np.uint8),
        'remove-button.png': np.zeros((20, 120, 3), np.uint8),
    }
    state = {'advanced': False, 'group_open': False, 'clicks': []}
    journey.foreground = lambda hwnd: None
    journey._settings_hwnd = lambda pid: 99
    journey.settings_advanced_open = lambda: state['advanced']
    journey.settings_group_open = lambda group: state['group_open']
    journey._scroll_settings_bottom = lambda hwnd, pid: None
    journey._dismiss_occluder_at = lambda x, y, pid: True
    journey.shot = lambda directory, name: str(Path(directory) / name)
    journey.snapshot = lambda: []

    def click(x, y):
        state['clicks'].append((x, y))
        if (x, y) == BUTTON_CENTER:
            state['advanced'] = True
            state['group_open'] = True

    journey.click = click
    return journey, state


def fake_find_template_center(scene, template, roi):
    if template.shape[:2] == (20, 90):
        return BUTTON_CENTER, .99
    return REMOVE_CENTER, .99


class AdvancedExpanderTests(unittest.TestCase):
    def run_stubbed(self, journey, fn):
        with patch.object(journey_windows.vision, 'capture',
                          return_value=np.zeros((800, 1280, 3), np.uint8)), \
             patch.object(journey_windows.vision, 'find_template_center',
                          side_effect=fake_find_template_center), \
             patch('time.sleep', lambda seconds: None):
            return fn()

    def test_advanced_template_missing_is_rig_failure(self):
        journey, _ = make_stub()
        journey.templates = {}
        with self.assertRaises(JourneyFailure) as caught:
            journey.open_advanced_expander(99, 4321)
        self.assertEqual(caught.exception.code, 2)
        self.assertEqual(caught.exception.reason, 'RIG_ADVANCED_BUTTON_NOT_FOUND')

    def test_advanced_row_low_score_is_rig_failure(self):
        journey, _ = make_stub()
        with patch.object(journey_windows.vision, 'capture',
                          return_value=np.zeros((800, 1280, 3), np.uint8)), \
             patch.object(journey_windows.vision, 'find_template_center',
                          return_value=((640, 443), .5)):
            with self.assertRaises(JourneyFailure) as caught:
                journey.open_advanced_expander(99, 4321)
        self.assertEqual(caught.exception.reason, 'RIG_ADVANCED_BUTTON_NOT_FOUND')
        self.assertEqual(caught.exception.details['score'], .5)

    def test_advanced_click_not_opening_is_rig_failure(self):
        journey, state = make_stub()
        journey.click = lambda x, y: state['clicks'].append((x, y))
        with self.assertRaises(JourneyFailure) as caught:
            self.run_stubbed(journey,
                             lambda: journey.open_advanced_expander(99, 4321))
        self.assertEqual(caught.exception.reason, 'RIG_ADVANCED_NOT_OPENED')

    def test_compact_opens_advanced_then_system_reachable(self):
        journey, state = make_stub()
        with tempfile.TemporaryDirectory() as directory:
            self.run_stubbed(journey,
                             lambda: journey.remove_account(Path(directory)))
        # Advanced was opened first, then the Remove button was clicked;
        # the System group gate passed because opening Advanced set the
        # full group mask, exactly as the shipped product behaves.
        self.assertEqual(state['clicks'], [BUTTON_CENTER, REMOVE_CENTER])
        self.assertTrue(state['advanced'])

    def test_system_still_closed_after_advanced_is_rig_failure(self):
        journey, state = make_stub()
        journey.settings_group_open = lambda group: False
        with tempfile.TemporaryDirectory() as directory:
            with self.assertRaises(JourneyFailure) as caught:
                self.run_stubbed(journey,
                                 lambda: journey.remove_account(Path(directory)))
        self.assertEqual(caught.exception.reason, 'RIG_SYSTEM_GROUP_NOT_OPENED')


class TemplateAssetTests(unittest.TestCase):
    # The on-disk template asset still shows the 1.3.3 full-width row
    # until the placement capture lands (CP2 of the placement package
    # swaps advanced-row.png for advanced-button.png and rewrites this
    # class to match). These two tests pin the CURRENT asset.
    def test_load_templates_includes_advanced_row(self):
        _, templates = vision.load_templates(TEMPLATES)
        self.assertIn('advanced-row.png', templates)
        self.assertEqual(templates['advanced-row.png'].shape[:2], (34, 420))

    def test_advanced_template_self_match_in_scene(self):
        _, templates = vision.load_templates(TEMPLATES)
        template = templates['advanced-row.png']
        scene = np.full((800, 1280, 3), 255, np.uint8)
        scene[426:426 + 34, 430:430 + 420] = template
        center, score = vision.find_template_center(
            scene, template, [417, 235, 446, 273])
        self.assertEqual(center, (640, 443))
        self.assertGreaterEqual(score, vision.MATCH_THRESHOLD)
