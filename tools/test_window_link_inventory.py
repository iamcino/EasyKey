#!/usr/bin/env python3
"""Every declared root UI property and callback has a stage-one disposition.

The stage-one subset is intentionally limited to the Settings home page.
"deferred" is an explicit blocker for any claim that stage two is implemented.
"""
import json
import re
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
UI = ROOT / "crates/easykey2/ui"
INVENTORY = ROOT / "crates/easykey2/window-link-inventory.json"


def declarations(file):
    source = (UI / file).read_text(encoding="utf-8")
    component = re.search(r"^export component (SettingsWindow|OnboardingWindow) inherits Window \{", source, re.M)
    if not component:
        raise ValueError(file)
    block = source[component.end():]
    pattern = re.compile(r"^    (?:(?:in-out|in|out|pure|private) )?(?:property\s*<[^>]+>\s+([\w-]+)|callback\s+([\w-]+)\s*\()", re.M)
    return {("property:" if p else "callback:") + (p or c) for p,c in pattern.findall(block)}


class WindowLinkInventory(unittest.TestCase):
    def test_every_root_declaration_has_disposition(self):
        data = json.loads(INVENTORY.read_text(encoding="utf-8"))
        for file, entries in data.items():
            observed = declarations(file)
            self.assertEqual(observed, set(entries), f"unclassified or obsolete entries in {file}")
            for name, disposition in entries.items():
                self.assertIn(disposition, ("shell_to_window", "window_to_shell", "local", "deferred"), name)
        for name in ("mode", "input-method", "encoding"):
            self.assertEqual(data["app.slint"]["property:" + name], "shell_to_window")
        self.assertEqual(data["app.slint"]["callback:int-setting-changed"], "window_to_shell")
        self.assertEqual(data["app.slint"]["callback:close-window"], "window_to_shell")
        self.assertTrue(all(x in ("local", "deferred") for x in data["onboarding.slint"].values()))


if __name__ == "__main__":
    unittest.main()
