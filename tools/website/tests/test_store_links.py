"""A page that sends people to the extension in the Chrome Web Store names Edge's own store too.

    python -m unittest discover -s tools/website/tests

Edge has the extension in Microsoft Edge Add-ons. The first change that linked it there reached the
help and the questions but not the website's buttons, so Edge users were still sent to Chrome's store.
"""
import re
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[3]
CHROME = re.compile(r"\{\{CWS\}\}|<!--@cws-->|chromewebstore\.google\.com/detail/mister-download-manager")
EDGE = re.compile(r"\{\{EDGE\}\}|<!--@edge-->|microsoftedge\.microsoft\.com/addons/detail/mister-download-manager")
# Pages that name the store for another reason than adding the extension.
OTHER_REASON = {
    "website/content/agents.md",  # where the site's figures are read; Edge's listing gives none yet
}


def pages() -> list[Path]:
    web = ROOT / "website"
    return [ROOT / "README.md", *(ROOT / "docs").glob("*.md"), *web.glob("*.html"), *(web / "content").rglob("*.md")]


class StoreLinks(unittest.TestCase):
    def test_every_page_with_chromes_store_has_edges(self):
        found = {p.relative_to(ROOT).as_posix(): p.read_text(encoding="utf-8") for p in pages()}
        with_chrome = {name for name, text in found.items() if CHROME.search(text)}
        self.assertIn("website/index.html", with_chrome)
        missing = sorted(n for n in with_chrome - OTHER_REASON if not EDGE.search(found[n]))
        self.assertEqual(missing, [], "pages with the Chrome Web Store's link and not Edge's")

    def test_content_pages_write_the_addresses_out(self):
        """The short names are filled in on the HTML pages only: in content/ they'd show as they are."""
        short = re.compile(r"\{\{(CWS|EDGE|AMO)\}\}")
        bad = [p.name for p in (ROOT / "website" / "content").rglob("*.md") if short.search(p.read_text(encoding="utf-8"))]
        self.assertEqual(bad, [])



if __name__ == "__main__":
    unittest.main()
