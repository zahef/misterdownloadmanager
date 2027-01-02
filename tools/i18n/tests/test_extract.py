"""tools/i18n/extract.py: which arguments of a call are a text for the catalogs. The `//` of an
address inside a text (`https://`) starts no comment, and an address alone is no text.

    python -I -m unittest discover -s tools/i18n/tests -v
"""

import sys
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
import extract  # noqa: E402


def first(call):
    """The text extract.py reads as the first argument of `call`."""
    spans, _ = extract.split_args(call, call.index("("))
    return extract.literal(call, spans[0])


class Literal(unittest.TestCase):
    def test_a_text_with_an_address_in_it_is_whole(self):
        self.assertEqual(first('t("It starts with http:// or https://")'),
                         "It starts with http:// or https://")
        self.assertEqual(first('t("Type the server\'s https:// address.")'),
                         "Type the server's https:// address.")
        self.assertEqual(first('t("Say \\"http://\\" first")'), 'Say "http://" first')

    def test_comments_around_a_text_are_left_out(self):
        self.assertEqual(first('mark(\n    // i18n: why "OK" is greyed\n    "Go to http://",\n)'),
                         "Go to http://")
        self.assertEqual(first('t(\n    "Open" // the button, see https://x.test\n)'), "Open")
        self.assertIsNone(first('t(\n    // "Open"\n    label)'))

    def test_an_address_alone_is_not_a_text(self):
        self.assertIsNone(first('row("https://files.example.test/a.zip")'))
        self.assertIsNone(first('row("http://files.test/b/master.mp4", 3)'))


if __name__ == "__main__":
    unittest.main()
