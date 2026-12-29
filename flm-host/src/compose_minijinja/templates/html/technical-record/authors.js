// FLM renders a group of lines per author. Keep the rendered spans (including
// links and math) and collect repeated details in order of first appearance.
(() => {
  const symbols = ["*", "†", "‡", "§", "¶"];
  const noteMark = i => symbols[i % symbols.length].repeat(1 + Math.floor(i / symbols.length));

  function byline(block) {
    const authors = block.querySelectorAll(":scope > .flm-pres-lines");
    if (!authors.length) return;

    const first = authors[0].querySelector(".flm-metadata-author-affiliation");
    const shared = first && [...authors].every(author => {
      const entries = author.querySelectorAll(".flm-metadata-author-affiliation");
      return entries.length === 1 && first.isEqualNode(entries[0]);
    });
    const affiliations = new Map();
    const notes = new Map();
    const names = document.createElement("div");
    for (const author of authors) {
      const name = author.querySelector(".flm-metadata-author-name");
      if (names.childNodes.length) names.append(", ");
      names.append(name);

      const marks = new Set();
      for (const detail of author.querySelectorAll(
        ".flm-metadata-author-affiliation, .flm-metadata-author-email, .flm-metadata-author-note"
      )) {
        const affiliation = detail.classList.contains("flm-metadata-author-affiliation");
        const group = affiliation ? affiliations : notes;
        const key = detail.innerHTML;
        if (!group.has(key)) {
          const mark = affiliation ? (shared ? "" : String(group.size + 1))
                                   : (authors.length === 1 ? "" : noteMark(group.size));
          group.set(key, { mark, detail });
        }
        const { mark } = group.get(key);
        if (mark) marks.add(mark);
      }
      if (marks.size) {
        const sup = document.createElement("sup");
        sup.textContent = [...marks].join(",");
        name.append(sup);
      }
    }

    block.replaceChildren(names);
    for (const group of [affiliations, notes]) {
      if (!group.size) continue;
      const row = document.createElement("div");
      row.className = "record-details";
      for (const { mark, detail } of group.values()) {
        if (mark) {
          const sup = document.createElement("sup");
          sup.textContent = mark;
          detail.prepend(sup, " ");
        }
        row.append(detail);
      }
      block.append(row);
    }
  }

  const format = root => root.querySelectorAll(".flm-metadata-author").forEach(byline);
  format(document);
  document.addEventListener("flm:region-updated", event => format(event.target));
})();
