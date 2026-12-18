import assert from "node:assert/strict";
import { test } from "node:test";
import { potongTeks } from "./teks-kata.mjs";

test("a narration is cut into short pieces that fill the span in order", () => {
  const p = potongTeks([{ text: "Gedung ini berdiri di atas tanah reklamasi yang lembek.", from: 0, to: 120 }]);
  assert.ok(p.length >= 4, JSON.stringify(p));
  assert.equal(p[0].from, 0);
  assert.equal(p.at(-1).to, 120);
  for (const piece of p) {
    assert.ok(piece.teks.split(" ").length <= 2, piece.teks);
    assert.ok(piece.to > piece.from);
  }
  for (let i = 1; i < p.length; i++) assert.ok(p[i].from >= p[i - 1].to, "no overlap");
  assert.equal(p.map((x) => x.teks).join(" "), "Gedung ini berdiri di atas tanah reklamasi yang lembek.");
});

test("a long word stands alone and a comma ends a piece", () => {
  const p = potongTeks([{ text: "Pondasinya, menggunakan tiang", from: 0, to: 60 }]);
  assert.deepEqual(
    p.map((x) => x.teks),
    ["Pondasinya,", "menggunakan", "tiang"],
  );
});

test("each spoken line keeps its own time and silence between lines stays empty", () => {
  const p = potongTeks([
    { text: "Halo semua.", from: 0, to: 30 },
    { text: "Hai!", from: 45, to: 60 },
  ]);
  assert.deepEqual(p.at(-1), { teks: "Hai!", from: 45, to: 60 });
  assert.ok(p.filter((x) => x.from < 45).every((x) => x.to <= 30));
});

test("empty text and empty spans give nothing", () => {
  assert.deepEqual(potongTeks([{ text: "  ", from: 0, to: 30 }]), []);
  assert.deepEqual(potongTeks([{ text: "Kata", from: 10, to: 10 }]), []);
  assert.deepEqual(potongTeks(undefined), []);
});
