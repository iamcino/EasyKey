import unittest
from unittest.mock import patch
from journey import trace_restart, JourneyFailure


class ClassificationR4Tests(unittest.TestCase):
    def trace(self, snapshots, **kw):
        snapshots = iter(snapshots)
        last = []
        def snap():
            nonlocal last
            last = next(snapshots, last)
            return last
        ticks = iter(i * .001 for i in range(1000))
        with patch('journey.time.monotonic', side_effect=lambda: next(ticks)), patch('journey.time.sleep'):
            return trace_restart(10, 'C:/EasyKey.exe', 'abc', snap, timeout=.01, interval=0, **kw)

    def test_trigger_menu_open_false_rc2(self):
        with self.assertRaises(JourneyFailure) as caught:
            self.trace([[(10, 'C:/EasyKey.exe')]], trigger_menu_open=False)
        self.assertEqual(caught.exception.code, 2)
        self.assertEqual(caught.exception.reason, 'trigger_not_fired')

    def test_trigger_menu_open_true_updater_false_old_pid_alive_rc1(self):
        with self.assertRaises(JourneyFailure) as caught:
            self.trace([[(10, 'C:/EasyKey.exe'), (11, 'C:/EasyKey.exe')]], trigger_menu_open=True, updater_observed=False)
        self.assertEqual(caught.exception.code, 1)
        self.assertEqual(caught.exception.reason, 'old_pid_alive')

    def test_updater_observed_true_old_pid_alive_rc1(self):
        with self.assertRaises(JourneyFailure) as caught:
            self.trace([[(10, 'C:/EasyKey.exe'), (11, 'C:/EasyKey.exe')]], updater_observed=True)
        self.assertEqual(caught.exception.code, 1)
        self.assertEqual(caught.exception.reason, 'old_pid_alive')


if __name__ == '__main__':
    unittest.main()
