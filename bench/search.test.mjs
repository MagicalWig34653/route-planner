import assert from "node:assert/strict";
import { test } from "node:test";
import { fold, search, SearchFile } from "./public/search.js";

const NONE = 0xffffffff;

function file(names) {
  const rows = names.flatMap(([, entries]) => entries);
  const text = Buffer.from(names.map(([name]) => name).join("\n"));
  let header = JSON.stringify({ names: names.length, entries: rows.length, text: text.length });
  header = header.padEnd(Math.ceil(header.length / 4) * 4);
  const pad = (typed) => Buffer.concat([Buffer.from(typed.buffer), Buffer.alloc(-typed.byteLength & 3)]);
  const all = Buffer.concat([
    pad(Uint32Array.of(header.length)), Buffer.from(header),
    pad(Int32Array.from(rows, (r) => r[0] * 1e4)), pad(Int32Array.from(rows, (r) => r[1] * 1e4)),
    pad(Uint32Array.from(rows, (r) => r[2])), pad(Uint16Array.from(names, ([, e]) => e.length)),
    pad(Uint8Array.from(rows, (r) => r[3])), text,
  ]);
  return new SearchFile(new Uint8Array(all).buffer);
}

const places = file([
  ["München", [[11.57, 48.14, NONE, 0]]],
  ["Munich", [[11.57, 48.14, NONE, 0]]],
  ["Neustadt", [[8.1, 49.3, 0, 1]]],
  ["Neustadt", [[11.0, 50.3, 0, 1]]],
  ["Bad Neustadt", [[10.2, 50.3, 0, 1]]],
]);
const region = file([
  ["Hauptstraße", [[8.11, 49.31, 2, 15], [11.01, 50.31, 3, 15], [11.6, 48.1, 0, 15]]],
  ["Straße des 17. Juni", [[11.6, 48.15, 0, 15]]],
]);
const names = (hits) => hits.map((hit) => hit.name);

test("folding drops accents and punctuation but keeps lines", () => {
  assert.equal(fold("Łódź–Süd\nSt.-Foy"), "lodz sud\nst foy");
});

test("finds with and without umlauts, once per place", () => {
  for (const query of ["münch", "munchen", "Muenchen"]) assert.deepEqual(names(search(places, region, query, [11, 48])), ["München"]);
});

test("same name: the one near the visible map comes first", () => {
  assert.equal(search(places, region, "Neustadt", [11, 50])[0].lon, 11);
  assert.equal(search(places, region, "Neustadt", [8, 49])[0].lon, 8.1);
});

test("street with place", () => {
  const hits = search(places, region, "Hauptstr Muenchen", [8, 49]);
  assert.deepEqual(hits.map((hit) => [hit.name, hit.near]), [["Hauptstraße", "München"]]);
});

test("matches at the start of any word, also after punctuation", () => {
  assert.deepEqual(names(search(places, region, "17 juni", [11, 48])), ["Straße des 17. Juni"]);
  assert.deepEqual(search(places, region, "xyz", [11, 48]), []);
  assert.deepEqual(search(places, region, "  ", [11, 48]), []);
});
