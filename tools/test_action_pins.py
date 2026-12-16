import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

import action_pins as pins


class PinTests(unittest.TestCase):
    @patch("action_pins.publish")
    @patch("action_pins.git")
    def test_group_then_noop(self, git, publish):
        old, new, other = "a" * 40, "b" * 40, "c" * 40
        git.return_value = (f"{old} refs/tags/v1.0.0\n{other} refs/tags/v1.1.0\n"
                            f"{new} refs/tags/v1.1.0^{{}}\n{other} refs/tags/v2.0.0")
        pins.releases.cache_clear()
        self.addCleanup(pins.releases.cache_clear)
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            paths = [root / "a.yml", root / "b.yaml"]
            for path in paths:
                path.write_bytes(f"  - uses: org/action/init@{old} # v1\r\n".encode())
            pins.main(root, push=True)
            publish.assert_called_once_with()
            for path in paths:
                self.assertEqual(path.read_bytes(),
                                 f"  - uses: org/action/init@{new} # v1.1.0\r\n".encode())
            publish.reset_mock()
            pins.main(root, push=True)
            publish.assert_not_called()
            git.assert_called_once()


if __name__ == "__main__":
    unittest.main()
