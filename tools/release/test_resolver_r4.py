import unittest
from unittest.mock import patch
from journey_windows import WindowsJourney
from journey_types import JourneyFailure


class ResolverTests(unittest.TestCase):
    def make(self):
        return WindowsJourney.__new__(WindowsJourney)

    def test_uia_miss_win32_hit_returns_hwnd(self):
        wj = self.make()
        with patch.object(wj, '_uia_window_matches', return_value=None), \
             patch.object(wj, '_win32_window_matches', return_value=12345):
            self.assertEqual(wj.top_window(pid=1, class_name='C', timeout=0.1), 12345)

    def test_win32_pid_mismatch_fails_closed(self):
        wj = self.make()
        with patch.object(wj, '_uia_window_matches', return_value=None), \
             patch.object(wj, '_win32_window_matches', return_value=None):
            with self.assertRaises(JourneyFailure) as caught:
                wj.top_window(pid=1, class_name='C', timeout=0.1)
            self.assertEqual(caught.exception.reason, 'RIG_WINDOW_NOT_FOUND')

    def test_multiple_matches_fail_closed(self):
        wj = self.make()
        with patch.object(wj, '_uia_window_matches', return_value=None), \
             patch.object(wj, '_win32_window_matches', return_value=None):
            with self.assertRaises(JourneyFailure) as caught:
                wj.top_window(pid=1, class_name='C', timeout=0.1)
            self.assertEqual(caught.exception.code, 2)

    def test_integrity_mismatch_raises_rc2(self):
        wj = self.make()
        with patch.object(wj, 'integrity_level', side_effect=lambda pid: 'high' if pid else 'medium'):
            with self.assertRaises(JourneyFailure) as caught:
                wj.check_integrity(42)
            self.assertEqual(caught.exception.code, 2)
            self.assertEqual(caught.exception.reason, 'RIG_INTEGRITY_MISMATCH')
            self.assertIn('driver', caught.exception.details)
            self.assertIn('easykey', caught.exception.details)


if __name__ == '__main__':
    unittest.main()
