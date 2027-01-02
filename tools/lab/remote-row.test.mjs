// Remote's list, without a running server. Run with node --test tools/lab/remote-row.test.mjs.
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";
import { runInNewContext } from "node:vm";

const source = readFileSync(new URL("../../crates/remote/web/app.js", import.meta.url), "utf8");

// Let the page wire its listeners, leaving the first request pending. Fill the same row
// twice as the page does when the download changes state between two list refreshes.
const element = () => ({ addEventListener() {} });
const fill = runInNewContext(source + "\n((row, x, texts) => { TX = texts; fillRow(row, x); })", {
  document: { ...element(), getElementById: element, querySelector: element, querySelectorAll: () => [] },
  navigator: { language: "en" },
  fetch: () => new Promise(() => {}),
});
const active = { file: "Sample.zip", status: "Downloading", size: 1000, downloaded: 250, speed: 1 };
function row() {
  const cells = new Map();
  const li = { querySelector(key) {
    if (!cells.has(key)) cells.set(key, { style: {} });
    return cells.get(key);
  } };
  return (changes, texts = {}) => {
    fill(li, { ...active, ...changes }, texts);
    return li.querySelector(".detail").textContent;
  };
}

test("the estimate uses the remaining bytes and follows the page's language", () => {
  const detail = row();
  assert.match(detail({}), / · about 12 min 30 sec left$/);
  assert.match(detail({ size: 260, speed: 3 }), / · about 3 s left$/);
  assert.match(detail({ size: 369, speed: 2 }), / · about 1 min 0 sec left$/);
  assert.match(detail({ size: 7449, speed: 2 }), / · about 1 h 0 min left$/);
  assert.match(detail({ size: 8050 }, { speed_bits: "1" }), /Kbit\/s · about 2 h 10 min left$/);
  assert.match(detail({}, {
    "about {time} left": "noch etwa {time}",
    "{m} min {s} sec": "{m} Min {s} Sek",
  }), / · noch etwa 12 Min 30 Sek$/);
});

test("the estimate disappears when the row no longer has one", () => {
  const detail = row();
  for (const changes of [
    { size: null }, { size: 0 }, { speed: 0 }, { speed: undefined },
    { downloaded: 1000 }, { downloaded: 1001 }, { downloaded: 999, speed: 2 },
    ...["Stopped", "Queued", "Complete", "Error"].map((status) => ({ status })),
  ]) {
    assert.match(detail({}), / left$/);
    assert.doesNotMatch(detail(changes), /left|NaN|Infinity/);
  }
});
