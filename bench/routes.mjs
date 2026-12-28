// Repeatable random start and end points for the benchmark.
export const REGIONS = {
  // west, south, east, north: well inside one or two road network files
  uplands: [9.2, 50.6, 12.8, 52.4],
  dense: [5.2, 50.8, 7.9, 52.4],
  alps: [9.5, 46.2, 13.5, 47.9],
};
export const DISTANCES_KM = [5, 10, 20, 30, 50, 80, 120, 160];

export function randomSource(seed) {
  let state = seed;
  return () => {
    state = (state + 0x6d2b79f5) | 0;
    let t = Math.imul(state ^ (state >>> 15), 1 | state);
    t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t;
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
}

/** [lon, lat, lon, lat] about km apart in a straight line, both inside the region. */
export function randomPair(random, [west, south, east, north], km) {
  for (;;) {
    const lon = west + random() * (east - west), lat = south + random() * (north - south);
    const angle = random() * 2 * Math.PI;
    const lat2 = lat + (km / 111.2) * Math.cos(angle);
    const lon2 = lon + ((km / 111.2) * Math.sin(angle)) / Math.cos((lat * Math.PI) / 180);
    if (lon2 > west && lon2 < east && lat2 > south && lat2 < north) return [lon, lat, lon2, lat2].map((v) => Number(v.toFixed(5)));
  }
}
