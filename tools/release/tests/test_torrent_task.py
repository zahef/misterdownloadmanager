"""Windows setup must not reclaim torrent associations on an update (#4009)."""

from pathlib import Path
import unittest


class TorrentTask(unittest.TestCase):
    def test_associations_require_a_choice_each_time(self):
        script = (Path(__file__).resolve().parents[2] / "installer" / "mdm.iss").read_text(encoding="utf-8-sig")
        task, = (line for line in script.splitlines() if line.startswith('Name: "torrents";'))
        # unchecked covers a clean install. checkedonce also clears a previously
        # remembered task, including in the silent installer run by Update now.
        flags = task.partition("Flags:")[2].split()
        self.assertIn("unchecked", flags)
        self.assertIn("checkedonce", flags)
        for line in script.splitlines():
            if line.startswith("Root:") and ("Software\\Classes\\" in line or "Capabilities" in line):
                if "torrent" in line.lower() or "magnet" in line.lower():
                    self.assertIn("Tasks: torrents", line)
