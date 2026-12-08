import os
import sys
import unittest
from types import SimpleNamespace

from journey_windows import WindowsJourney


class IntegrityRealPathTests(unittest.TestCase):
    @unittest.skipUnless(sys.platform == 'win32', 'Windows only')
    def test_integrity_level_real_path(self):
        args = SimpleNamespace(from_exe=None, to_exe=None)
        wj = WindowsJourney(args)
        level = wj.integrity_level(None)
        self.assertIn(level, ('low', 'medium', 'high', 'system'))
        self.assertNotEqual(level, 'unknown')

    @unittest.skipUnless(sys.platform == 'win32', 'Windows only')
    def test_check_integrity_real_path(self):
        args = SimpleNamespace(from_exe=None, to_exe=None)
        wj = WindowsJourney(args)
        self.assertTrue(wj.check_integrity(os.getpid()))


if __name__ == '__main__':
    unittest.main()