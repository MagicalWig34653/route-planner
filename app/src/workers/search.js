// Place search without a server: the files are plain name lists, most important first.
const NONE = 0xffffffff;

const LETTERS = { ß: "ss", æ: "ae", œ: "oe", ø: "o", ł: "l", đ: "d", ð: "d", þ: "th", ı: "i" };

/** Lower case, no accents, everything but letters, digits and line breaks becomes a space. */
export function fold(text) {
  return text
    .normalize("NFD")
    .replace(/\p{M}+/gu, "")
    .toLowerCase()
    .replace(/[ßæœøłđðþı]/g, (letter) => LETTERS[letter])
    .replace(/[^\p{L}\p{N}\n]+/gu, " ");
}

export class SearchFile {
  constructor(buffer) {
    const size = new DataView(buffer).getUint32(0, true);
    const header = JSON.parse(new TextDecoder().decode(new Uint8Array(buffer, 4, size)));
    let at = 4 + size;
    const column = (Type, length) => {
      const values = new Type(buffer, at, length);
      at += Math.ceil(values.byteLength / 4) * 4;
      return values;
    };
    this.lon = column(Int32Array, header.entries);
    this.lat = column(Int32Array, header.entries);
    this.near = column(Uint32Array, header.entries);
    const counts = column(Uint16Array, header.names);
    this.kind = column(Uint8Array, header.entries);
    const text = new TextDecoder().decode(new Uint8Array(buffer, at, header.text));
    this.names = text.split("\n");
    this.first = new Uint32Array(header.names + 1);
    for (let i = 0; i < header.names; i++) this.first[i + 1] = this.first[i] + counts[i];
    // every line starts with a space, so " word" finds the start of any word
    this.folded = " " + fold(text).replaceAll("\n", "\n ").replaceAll("  ", " ");
    this.lineStart = new Uint32Array(header.names + 1);
    let line = 0;
    for (let i = this.folded.indexOf("\n"); i >= 0; i = this.folded.indexOf("\n", i + 1)) this.lineStart[++line] = i + 1;
    this.lineStart[header.names] = this.folded.length + 1;
  }

  line(position) {
    let low = 0, high = this.names.length;
    while (high - low > 1) {
      const middle = (low + high) >> 1;
      if (this.lineStart[middle] <= position) low = middle;
      else high = middle;
    }
    return low;
  }

  /** Lines with a word starting with the query, in file order. */
  *matches(query) {
    const wanted = " " + query;
    for (let i = this.folded.indexOf(wanted); i >= 0; ) {
      const line = this.line(i);
      yield line;
      i = this.folded.indexOf(wanted, this.lineStart[line + 1] - 1);
    }
  }

  exact(line, query) {
    return this.lineStart[line + 1] - this.lineStart[line] - 2 === query.length && this.folded.startsWith(query, this.lineStart[line] + 1);
  }
}

const MAX_LINES = 400;

/** Best hits; center is [lon, lat] of the visible map, regions are the detailed files around it. */
export function search(places, regions, text, center, limit = 8) {
  const words = fold(text).trim();
  if (!words) return [];
  const hits = collect(places, regions, words, center);
  // "Koeln" means "Köln", even when some street really is spelled "Koelner Weg"
  const plain = words.replace(/([aou])e/g, "$1");
  if (plain !== words) hits.push(...collect(places, regions, plain, center));
  const seen = new Set();
  return hits
    .sort((a, b) => a.score - b.score)
    .filter((hit) => {
      const key = `${hit.lon},${hit.lat}`;
      return !seen.has(key) && seen.add(key);
    })
    .slice(0, limit)
    .map(({ score, ...hit }) => hit);
}

function collect(places, regions, words, center) {
  const hits = [];
  add(hits, places, places, words, null, center);
  for (const region of regions) {
    add(hits, region, places, words, null, center);
    // "main street springfield": the last words may name the place
    const parts = words.split(" ");
    for (let i = parts.length - 1; i > 0; i--) add(hits, region, places, parts.slice(0, i).join(" "), parts.slice(i).join(" "), center);
  }
  return hits;
}

const nameOf = (places, line) => (line === NONE ? null : places.names[line]);

/** Suburbs and villages belong to a town, cities and towns stand for themselves. */
function townOf(places, line) {
  if (line === NONE) return NONE;
  const entry = places.first[line];
  return places.kind[entry] >= 2 ? places.near[entry] : NONE;
}

function add(hits, file, places, query, place, center) {
  let lines = 0;
  const squeeze = Math.cos((center[1] * Math.PI) / 180);
  for (const line of file.matches(query)) {
    const exact = file.exact(line, query);
    for (let i = file.first[line]; i < file.first[line + 1]; i++) {
      const near = file.near[i];
      if (place !== null) {
        if (![near, townOf(places, near)].some((line) => line !== NONE && places.folded.startsWith(place, places.lineStart[line] + 1))) continue;
      }
      const lon = file.lon[i] / 1e4, lat = file.lat[i] / 1e4;
      const degrees = Math.hypot((lon - center[0]) * squeeze, lat - center[1]);
      // small numbers win: whole-name match, then kind, then distance (doubling counts like one kind)
      const score = (exact ? 0 : 6) + Math.min(file.kind[i], 4) * 1.5 + Math.log2(1 + degrees * 111);
      hits.push({ name: file.names[line], near: nameOf(places, near), town: nameOf(places, townOf(places, near)), kind: file.kind[i], lon, lat, score });
    }
    if (++lines >= MAX_LINES) break;
  }
}

export async function loadSearchFile(url) {
  const response = await fetch(url);
  if (!response.ok) throw new Error(`search file ${url}: ${response.status}`);
  const stream = response.body.pipeThrough(new DecompressionStream("gzip"));
  return new SearchFile(await new Response(stream).arrayBuffer());
}
