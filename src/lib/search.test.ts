import { describe, expect, it } from "vitest";
import { SAMPLE_FILES } from "./sample-files";
import { formatSize, highlight, isEmpty, parseQuery, search } from "./search";

describe("parseQuery", () => {
  it("splits words and lowercases them", () => {
    expect(parseQuery("  Invoice   MARCH ")).toEqual({ terms: ["invoice", "march"], ext: null });
  });

  it("reads an ext: filter with or without a dot", () => {
    expect(parseQuery("report ext:PDF")).toEqual({ terms: ["report"], ext: "pdf" });
    expect(parseQuery("ext:.mp4")).toEqual({ terms: [], ext: "mp4" });
  });

  it("splits a word on path separators, like the engine", () => {
    expect(parseQuery("Notes\\todo")).toEqual({ terms: ["notes", "todo"], ext: null });
    expect(parseQuery("src/lib/")).toEqual({ terms: ["src", "lib"], ext: null });
    expect(parseQuery("\\\\ //")).toEqual({ terms: [], ext: null });
  });

  it("drops repeated words", () => {
    expect(parseQuery("img IMG img").terms).toEqual(["img"]);
  });

  it("ignores an ext: filter with no value", () => {
    expect(parseQuery("ext:")).toEqual({ terms: [], ext: null });
    expect(isEmpty(parseQuery("ext:"))).toBe(true);
  });
});

describe("search", () => {
  it("returns nothing for an empty query", () => {
    expect(search(SAMPLE_FILES, parseQuery("   "), 8)).toEqual({ total: 0, hits: [] });
  });

  it("requires every word to appear in the path", () => {
    const { total, hits } = search(SAMPLE_FILES, parseQuery("invoice march 2026"), 50);
    expect(total).toBe(2);
    for (const hit of hits) {
      expect(hit.lower).toContain("invoice");
      expect(hit.lower).toContain("march");
      expect(hit.lower).toContain("2026");
    }
  });

  it("matches folder names as well as file names", () => {
    const { total } = search(SAMPLE_FILES, parseQuery("node_modules"), 1);
    expect(total).toBe(240);
  });

  it("filters by extension exactly", () => {
    const { total, hits } = search(SAMPLE_FILES, parseQuery("ext:mp4"), 100);
    expect(total).toBe(60);
    expect(hits.every((hit) => hit.ext === "mp4")).toBe(true);
    expect(search(SAMPLE_FILES, parseQuery("ext:mp"), 1).total).toBe(0);
  });

  it("finds a file by a path typed with either separator, and highlights it", () => {
    for (const typed of ["notes\\todo", "notes/todo"]) {
      const query = parseQuery(typed);
      const { total, hits } = search(SAMPLE_FILES, query, 8);
      expect(total).toBe(1);
      const file = hits[0]!;
      expect(file.name).toBe("todo.md");
      const marked = [...highlight(file.dir, query.terms), ...highlight(file.name, query.terms)]
        .filter((segment) => segment.hit)
        .map((segment) => segment.text.toLowerCase());
      expect(marked).toEqual(["notes", "todo"]);
    }
  });

  it("counts every match but returns only the first few", () => {
    const { total, hits } = search(SAMPLE_FILES, parseQuery("img"), 8);
    expect(total).toBe(1200);
    expect(hits).toHaveLength(8);
  });
});

describe("highlight", () => {
  it("marks each match and keeps the original casing", () => {
    expect(highlight("Invoice-March.pdf", ["invoice", "pdf"])).toEqual([
      { text: "Invoice", hit: true },
      { text: "-March.", hit: false },
      { text: "pdf", hit: true },
    ]);
  });

  it("merges overlapping matches", () => {
    expect(highlight("abcdef", ["abc", "bcd"])).toEqual([
      { text: "abcd", hit: true },
      { text: "ef", hit: false },
    ]);
  });

  it("returns the text unmarked when nothing matches", () => {
    expect(highlight("notes.md", ["xyz"])).toEqual([{ text: "notes.md", hit: false }]);
    expect(highlight("", ["a"])).toEqual([]);
  });

  it("puts the segments back together into the original text", () => {
    const text = "D:\\Photos\\2025\\Hunza\\IMG_2041.jpg";
    const joined = highlight(text, ["hunza", "20", "jpg"])
      .map((segment) => segment.text)
      .join("");
    expect(joined).toBe(text);
  });
});

describe("formatSize", () => {
  it("picks a readable unit", () => {
    expect(formatSize(512)).toBe("512 B");
    expect(formatSize(1536)).toBe("1.5 KB");
    expect(formatSize(250 * 1024 * 1024)).toBe("250 MB");
    expect(formatSize(4.2 * 1024 ** 3)).toBe("4.2 GB");
  });

  it("moves to the next unit when rounding reaches 1024", () => {
    expect(formatSize(1024 * 1024 - 1)).toBe("1.0 MB");
    expect(formatSize(1023)).toBe("1023 B");
    expect(formatSize(1024)).toBe("1.0 KB");
  });

  it("drops the decimal when rounding reaches 100", () => {
    expect(formatSize(99.96 * 1024)).toBe("100 KB");
    expect(formatSize(99.94 * 1024)).toBe("99.9 KB");
  });

  it("handles zero and the largest unit", () => {
    expect(formatSize(0)).toBe("0 B");
    expect(formatSize(5 * 1024 ** 5)).toBe("5120 TB");
  });
});

describe("sample files", () => {
  it("builds the same list every time, with no repeated paths", () => {
    const paths = new Set(SAMPLE_FILES.map((file) => file.dir + file.name));
    expect(paths.size).toBe(SAMPLE_FILES.length);
    expect(SAMPLE_FILES.length).toBeGreaterThan(2000);
  });
});
