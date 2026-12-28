#!/usr/bin/env python3
import unittest

import gitlab_links as g


def link(name, address, kind="package"):
    return {"id": 7, "name": name, "direct_asset_url": address, "link_type": kind}


class Links(unittest.TestCase):
    def test_only_a_link_without_its_address_changes(self):
        good = link("a.exe", g.download_address("v2.1.2", "a.exe"))
        bare = link("b.json", "https://gitlab.com/api/v4/projects/1/packages/generic/b.json")
        self.assertEqual(g.changes("v2.1.2", [good, bare]), [
            (7, {"name": "b.json", "direct_asset_path": "/b.json", "link_type": "package"}),
        ])

    def test_the_programs_inside_are_not_files_of_the_release(self):
        sums = b"aa  EasyKey-Setup-2.1.2.exe\nbb  x64/EasyKey.exe\n\ncc  easykey-update.json\n"
        self.assertEqual(g.released_files(sums),
                         {"EasyKey-Setup-2.1.2.exe": "aa", "easykey-update.json": "cc"})


if __name__ == "__main__":
    unittest.main()
