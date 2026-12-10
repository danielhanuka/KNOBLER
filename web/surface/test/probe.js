(fixtures, errors) => {
  const surface = window.knoblerSurface;
  const root = document.querySelector("main");
  const assert = (result, message) => {
    if (!result) throw new Error(message);
  };
  const hex = value => Array.from(new TextEncoder().encode(value), byte =>
    byte.toString(16).padStart(2, "0")).join("");

  function selectedPayload(range) {
    const selection = getSelection();
    selection.removeAllRanges();
    selection.addRange(range);
    const data = new DataTransfer();
    root.dispatchEvent(new ClipboardEvent("copy", {
      clipboardData: data, bubbles: true, cancelable: true,
    }));
    selection.removeAllRanges();
    return data.getData("text/plain");
  }

  function checkCopy(expected, id) {
    const range = document.createRange();
    range.selectNodeContents(root);
    assert(hex(selectedPayload(range)) === expected, id + ": source copy");
  }

  function order(element) {
    const positions = [];
    const walk = document.createTreeWalker(element, NodeFilter.SHOW_TEXT);
    const segmenter = new Intl.Segmenter("he", { granularity: "grapheme" });
    for (let node = walk.nextNode(); node; node = walk.nextNode()) {
      for (const { segment, index } of segmenter.segment(node.data)) {
        if (!segment.trim()) continue;
        const range = document.createRange();
        range.setStart(node, index);
        range.setEnd(node, index + segment.length);
        const box = range.getBoundingClientRect();
        assert(box.width > 0 && box.height > 0, "Missing glyph bounds: " + segment);
        positions.push({ x: box.x + box.width / 2, y: box.y, segment });
      }
    }
    return positions.sort((a, b) => Math.abs(a.y - b.y) > 8 ? a.y - b.y : a.x - b.x)
      .map(({ segment }) => segment).join("");
  }

  const results = [];
  document.body.style.width = "760px";
  for (const fixture of fixtures) {
    surface.render([fixture]);
    const blocks = [...root.querySelectorAll("p, li, pre, td")];
    const expected = [fixture.direction].flat(2);
    const directions = blocks.map(block => getComputedStyle(block).direction);
    assert(JSON.stringify(directions) === JSON.stringify(expected), fixture.id + ": directions");
    assert(root.dir === "rtl" && root.lang === "he", "Hebrew chrome");
    assert(root.querySelectorAll("bdi").length === fixture.isolates.length +
      (fixture.surface === "list" ? blocks.length : fixture.surface === "diff" ? 2 : 0),
    fixture.id + ": isolates");
    if (fixture.surface === "table") {
      assert(blocks[0].getBoundingClientRect().x > blocks[1].getBoundingClientRect().x,
        "First table column must be on the right");
    }
    checkCopy(fixture.copy_utf8_hex, fixture.id);
    results.push({ id: fixture.id, directions, order: blocks.map(order) });
  }

  const markdown = "# בדיקה\r\n**ערך** עם `git diff`\r\n\r\n```js\r\n<sample>\r\n```\r\n";
  surface.render([{ surface: "markdown", logical: markdown }]);
  assert(root.querySelector("h1").textContent === "בדיקה", "Markdown heading");
  assert(root.querySelector("strong").textContent === "ערך", "Markdown emphasis");
  assert(root.querySelector("code").dir === "ltr", "Markdown inline code");
  assert(root.querySelector("pre").textContent === "<sample>\r\n", "Markdown literal code");
  checkCopy(hex(markdown), "Markdown CRLF");

  const path = fixtures.find(fixture => fixture.id === "path");
  surface.render([path]);
  const paragraph = root.querySelector("p");
  const range = document.createRange();
  range.setStart(paragraph.firstChild, 2);
  range.setEnd(paragraph.querySelector("bdi").firstChild, 7);
  assert(selectedPayload(range) === "תח הקובץ (src/שלו", "Mixed-direction partial copy");

  surface.render([]);
  for (const [kind, expected] of Object.entries(errors)) {
    surface.receive({ error: { message: "Diagnostic", data: { kind } } });
    const paragraphs = [...root.lastElementChild.querySelectorAll("p")].map(p => p.textContent);
    assert(JSON.stringify(paragraphs) === JSON.stringify(Object.values(expected)),
      "Hebrew KCP error: " + kind);
  }
  surface.configure({ theme: "dark", textScale: 2, reducedMotion: true });
  assert(root.dataset.theme === "dark" && root.style.fontSize === "2em", "Host appearance");
  return { fixtures: results, errors: Object.keys(errors).length };
}
