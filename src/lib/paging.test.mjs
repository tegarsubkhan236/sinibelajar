import test from "node:test";
import assert from "node:assert/strict";
import { PAGE_SIZE, clampPage, pageCount, pageOfIndex, pageSlice } from "./paging.ts";

test("lima gaya per halaman", () => {
  assert.equal(PAGE_SIZE, 5);
});

test("jumlah halaman membulat ke atas dan minimal satu", () => {
  assert.equal(pageCount(0), 1);
  assert.equal(pageCount(5), 1);
  assert.equal(pageCount(6), 2);
  assert.equal(pageCount(99), 20);
});

test("potongan halaman, termasuk halaman terakhir yang tidak penuh", () => {
  const items = Array.from({ length: 12 }, (_, i) => i);
  assert.deepEqual(pageSlice(items, 0), [0, 1, 2, 3, 4]);
  assert.deepEqual(pageSlice(items, 2), [10, 11]);
  assert.deepEqual(pageSlice([], 0), []);
});

test("halaman dijepit ke rentang yang ada", () => {
  assert.equal(clampPage(-3, 12), 0);
  assert.equal(clampPage(9, 12), 2);
  assert.equal(clampPage(1, 12), 1);
  assert.equal(clampPage(4, 0), 0);
});

test("halaman tempat sebuah gaya berada", () => {
  assert.equal(pageOfIndex(0), 0);
  assert.equal(pageOfIndex(4), 0);
  assert.equal(pageOfIndex(5), 1);
  assert.equal(pageOfIndex(-1), 0);
});
