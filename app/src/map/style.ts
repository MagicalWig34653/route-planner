// The bike map. A wide band marks a signed route, the line inside shows the surface.
// Surfaces differ in colour and in line pattern, so nobody depends on colour alone.
import type { ExpressionSpecification as Expression, FilterSpecification as Filter, LayerSpecification as Layer, LineLayerSpecification, StyleSpecification } from 'maplibre-gl';
import { dark, light, type Palette } from './palette';

export type MapKind = 'bike' | 'plain' | 'satellite';

type Any = any; // MapLibre's expression types do not survive being put together from parts
type LinePaint = LineLayerSpecification['paint'];

const text = (key: string): Any => ['coalesce', ['get', key], ''];
const kindIs = (...kinds: string[]): Any => ['in', ['get', 'kind'], ['literal', kinds]];
const has = (key: string, values: string[]): Any => ['in', text(key), ['literal', values]];

const BIG_ROADS = ['motorway', 'trunk', 'primary', 'secondary', 'tertiary', 'motorway_link', 'trunk_link', 'primary_link', 'secondary_link', 'tertiary_link'];
const SMALL_ROADS = ['unclassified', 'residential', 'living_street', 'road', 'pedestrian'];
const ASPHALT = ['asphalt', 'concrete', 'paved', 'chipseal', 'concrete:plates'];
const PAVING = ['paving_stones', 'sett', 'cobblestone', 'concrete:lanes', 'grass_paver', 'unhewn_cobblestone', 'bricks', 'metal', 'wood'];
const WORN = ['intermediate', 'bad', 'very_bad', 'horrible', 'very_horrible', 'impassable'];

/** Surface class of a way. What nobody entered stays "unknown", it is never guessed. */
const surfaceClass = (key: string, withCondition: boolean): Any => ['case',
  has(key, ASPHALT), withCondition ? ['case', has('smoothness', WORN), 'rough', 'asphalt'] : 'asphalt',
  has(key, PAVING), 'rough',
  ['any', ['!=', text(key), ''], ...(withCondition ? [has('tracktype', ['grade2', 'grade3', 'grade4', 'grade5'])] : [])], 'gravel',
  'unknown'];
const OWN_SURFACE = surfaceClass('surface', true);
const ROUTE_SURFACE: Any = ['case', ['==', ['get', 'cw_track'], true], surfaceClass('cw_surface', false), OWN_SURFACE];

/** Dash patterns in line widths; asphalt is a solid line. */
export const SURFACE_DASH = { asphalt: undefined, rough: [4, 1.4], gravel: [0.9, 1.3], unknown: [0.2, 2.6] } as const;
export type Surface = keyof typeof SURFACE_DASH;

const BIKE_WAYS: Any = ['any', kindIs('cycleway'), ['all', kindIs('path', 'footway', 'track', 'service'), ['==', ['get', 'bicycle'], 'designated']], ['==', ['get', 'bicycle_road'], true]];
const TRACKS: Any = ['all', kindIs('path', 'track', 'bridleway'), ['!=', ['get', 'bicycle'], 'designated'], ['!=', ['get', 'bicycle'], 'no']];

const width = (at10: number, at17: number): Any => ['interpolate', ['exponential', 1.6], ['zoom'], 10, at10, 17, at17];
const shift = (side: number): Any => ['interpolate', ['exponential', 1.6], ['zoom'], 10, side * 1.6, 17, side * 11];

function line(id: string, sourceLayer: string, filter: Filter | null, paint: LinePaint, extra: Partial<LineLayerSpecification> = {}): LineLayerSpecification {
  return { id, type: 'line', source: 'detail', 'source-layer': sourceLayer, ...(filter && { filter }), layout: { 'line-cap': 'round', 'line-join': 'round' }, paint, ...extra };
}

/** One layer per surface, because a line pattern cannot depend on the data. */
function bySurface(colours: Palette, id: string, sourceLayer: string, filter: Any, lineWidth: Any, surface: Any = OWN_SURFACE, paint: LinePaint = {}, minzoom = 12): Layer[] {
  return (Object.keys(SURFACE_DASH) as Surface[]).map((name) => {
    const is = ['==', surface, name], dash = SURFACE_DASH[name];
    return line(`${id}-${name}`, sourceLayer, (filter ? ['all', filter, is] : is) as Filter,
      { 'line-color': colours[name], 'line-width': lineWidth, ...(dash && { 'line-dasharray': [...dash] }), ...paint },
      { minzoom, layout: { 'line-cap': name === 'unknown' ? 'round' : 'butt', 'line-join': 'round' } });
  });
}

/** Bike lanes and tracks along a road, drawn on the side they are on. */
const roadside = (colours: Palette): Layer[] => (['left', 'right'] as const).flatMap((side) => {
  const sign = side === 'left' ? -1 : 1, own = `cws_${side}`;
  return [
    ...bySurface(colours, `track-${side}`, 'roads', ['==', ['get', `cw_${side}`], 'track'], width(1.1, 4), surfaceClass(own, false), { 'line-offset': shift(sign) }, 12.5),
    // a lane lies on the roadway, so the road's surface counts when the lane has none of its own
    ...bySurface(colours, `lane-${side}`, 'roads', ['==', ['get', `cw_${side}`], 'lane'], width(0.6, 1.8),
      ['case', ['!=', text(own), ''], surfaceClass(own, false), OWN_SURFACE], { 'line-offset': shift(sign * 0.8) }, 12.5),
  ];
});

/** First two of several route numbers: "R1;D3;E5" becomes "R1 · D3". */
const ROUTE_NUMBER: Any = ['let', 'all', ['get', 'ref'], ['let', 'first', ['index-of', ';', ['var', 'all']],
  ['case', ['==', ['var', 'first'], -1], ['var', 'all'],
    ['let', 'second', ['index-of', ';', ['var', 'all'], ['+', ['var', 'first'], 1]],
      ['concat', ['slice', ['var', 'all'], 0, ['var', 'first']], ' · ',
        ['case', ['==', ['var', 'second'], -1], ['slice', ['var', 'all'], ['+', ['var', 'first'], 1]], ['slice', ['var', 'all'], ['+', ['var', 'first'], 1], ['var', 'second']]]]]]]];

const POI_TEXT: Any = ['case',
  ['==', ['get', 'natural'], 'peak'], ['concat', '▲ ', text('name'), ' ', text('ele')],
  ['has', 'shop'], ['concat', '● ', ['coalesce', ['get', 'name'], 'Radladen']],
  ['==', ['get', 'amenity'], 'drinking_water'], 'Trinkwasser',
  ['==', ['get', 'amenity'], 'bicycle_repair_station'], 'Radreparatur',
  ['==', ['get', 'amenity'], 'bicycle_rental'], 'Radverleih',
  ['concat', '■ ', text('name')]];

function groundLayers(colours: Palette): Layer[] {
  return [
    { id: 'ground', type: 'background', paint: { 'background-color': colours.ground } },
    { id: 'cover', type: 'fill', source: 'cover', 'source-layer': 'cover', paint: { 'fill-color': ['match', ['coalesce', ['get', 'landuse'], ['get', 'natural'], ['get', 'leisure'], ''],
      ['farmland', 'allotments'], colours.farm,
      ['meadow', 'grass', 'grassland', 'orchard', 'vineyard', 'recreation_ground', 'cemetery'], colours.meadow,
      ['park', 'golf_course', 'pitch', 'garden'], colours.park,
      ['scrub', 'heath', 'wetland'], colours.heath,
      ['bare_rock', 'scree', 'quarry', 'sand', 'beach', 'glacier'], colours.rock,
      'rgba(0,0,0,0)'] } },
    { id: 'forest', type: 'fill', source: 'detail', 'source-layer': 'land', paint: { 'fill-color': colours.forest } },
    { id: 'urban', type: 'fill', source: 'detail', 'source-layer': 'urban', paint: { 'fill-color': colours.urban, 'fill-opacity': 0.8 } },
    { id: 'hills', type: 'hillshade', source: 'terrain', paint: { 'hillshade-exaggeration': 0.38, 'hillshade-shadow-color': colours.shadow, 'hillshade-highlight-color': colours.highlight, 'hillshade-accent-color': colours.shadow } },
    { id: 'sea', type: 'fill', source: 'ocean', 'source-layer': 'ocean', paint: { 'fill-color': colours.water } },
    { id: 'contour', type: 'line', source: 'contours', 'source-layer': 'contours', minzoom: 11, paint: { 'line-color': colours.contour, 'line-opacity': ['match', ['get', 'level'], 1, 0.75, 0.38], 'line-width': ['match', ['get', 'level'], 1, 1.1, 0.7] } },
    { id: 'lake', type: 'fill', source: 'detail', 'source-layer': 'water', filter: ['==', ['geometry-type'], 'Polygon'], paint: { 'fill-color': colours.water } },
    line('stream', 'water', ['==', ['geometry-type'], 'LineString'], { 'line-color': colours.stream, 'line-width': width(0.6, 3) }),
  ];
}

function roadLayers(colours: Palette, bike: boolean): Layer[] {
  const net: Any = ['match', ['get', 'net'], ['icn', 'ncn'], colours.national, 'rcn', colours.regional, colours.local];
  return [
    ...(bike ? [line('route-band', 'cycle', null, { 'line-color': net, 'line-opacity': 0.42, 'line-width': ['interpolate', ['linear'], ['zoom'], 6, 1.2, 10, 5, 13, 13, 15, 22] }, { layout: { 'line-cap': 'butt', 'line-join': 'round' } })] : []),
    line('quiet', 'roads', ['all', kindIs('footway', 'service', 'steps', ...(bike ? [] : ['path', 'track', 'cycleway', 'bridleway'])), ['!=', ['get', 'bicycle'], 'designated']], { 'line-color': colours.quiet, 'line-width': width(0.3, 1.5) }),
    line('small-road-edge', 'roads', kindIs(...SMALL_ROADS), { 'line-color': colours.roadEdge, 'line-width': width(1.2, 14) }),
    line('small-road', 'roads', kindIs(...SMALL_ROADS), { 'line-color': colours.road, 'line-width': width(0.7, 11) }),
    line('big-road-edge', 'roads', kindIs(...BIG_ROADS), { 'line-color': colours.bigRoadEdge, 'line-width': width(2, 19) }),
    line('big-road', 'roads', kindIs(...BIG_ROADS), { 'line-color': colours.bigRoad, 'line-width': width(1.2, 15) }),
    line('rail', 'rail', null, { 'line-color': colours.rail, 'line-width': width(0.6, 2.2) }),
    line('rail-gap', 'rail', null, { 'line-color': colours.railGap, 'line-width': width(0.3, 1.2), 'line-dasharray': [4, 4] }, { layout: { 'line-cap': 'butt' } }),
    line('border', 'borders', null, { 'line-color': colours.border, 'line-width': 1.1, 'line-opacity': 0.7, 'line-dasharray': [5, 2] }, { layout: { 'line-cap': 'butt' } }),
    line('ferry', 'transit', null, { 'line-color': colours.ferry, 'line-width': width(1, 2.6), 'line-dasharray': [3, 2] }, { layout: { 'line-cap': 'butt' } }),
    ...(bike ? [
      ...bySurface(colours, 'path', 'roads', TRACKS, width(0.5, 2.4), OWN_SURFACE, { 'line-opacity': 0.75 }),
      ...roadside(colours),
      ...bySurface(colours, 'bikeway', 'roads', BIKE_WAYS, width(1.2, 5)),
      ...bySurface(colours, 'route', 'cycle', null, width(1.4, 5), ROUTE_SURFACE),
    ] : []),
  ];
}

function labelLayers(colours: Palette, bike: boolean, scale: number): Layer[] {
  const size = (px: number) => px * scale, halo = { 'text-halo-color': colours.halo, 'text-halo-width': 2 };
  const regular = ['Noto Sans Regular'], medium = ['Noto Sans Medium'];
  const symbol = (id: string, sourceLayer: string, filter: Filter | null, layout: Any, paint: Any, extra: Any = {}): Layer =>
    ({ id, type: 'symbol', source: 'detail', 'source-layer': sourceLayer, ...(filter && { filter }), layout, paint: { ...halo, ...paint }, ...extra });
  return [
    { id: 'contour-label', type: 'symbol', source: 'contours', 'source-layer': 'contours', minzoom: 12, filter: ['all', ['>', ['get', 'level'], 0], ['!=', ['get', 'ele'], 0]],
      layout: { 'symbol-placement': 'line', 'text-field': ['concat', ['get', 'ele'], ' m'], 'text-font': regular, 'text-size': size(12) }, paint: { ...halo, 'text-color': colours.contourText } },
    symbol('street-name', 'roads', kindIs(...BIG_ROADS, ...SMALL_ROADS), { 'symbol-placement': 'line', 'text-field': ['get', 'name'], 'text-font': regular, 'text-size': size(13) }, { 'text-color': colours.streetText }, { minzoom: 14 }),
    symbol('poi', 'pois', ['any', ['==', ['get', 'natural'], 'peak'], ['==', ['get', 'railway'], 'station'], ['has', 'shop'], has('amenity', ['drinking_water', 'bicycle_repair_station', 'bicycle_rental'])],
      { 'text-field': POI_TEXT, 'text-font': medium, 'text-size': size(13) },
      { 'text-color': ['case', ['==', ['get', 'natural'], 'peak'], colours.peakText, ['==', ['get', 'amenity'], 'drinking_water'], colours.waterText, colours.stopText] }),
    ...(bike ? [symbol('junction', 'cycle_nodes', null, { 'text-field': ['get', 'ref'], 'text-font': medium, 'text-size': size(13) }, { 'text-color': colours.badgeText, 'text-halo-color': colours.badge, 'text-halo-width': 5 })] : []),
    symbol('place', 'places', kindIs('city', 'town', 'village', 'suburb', 'hamlet', 'municipality', 'borough'),
      { 'symbol-sort-key': ['-', 0, ['coalesce', ['get', 'population'], 0]], 'text-field': ['get', 'name'], 'text-font': medium, 'text-max-width': 8,
        'text-size': ['interpolate', ['linear'], ['zoom'],
          4, ['match', ['get', 'kind'], ['city', 'town'], size(14), size(12)],
          11, ['match', ['get', 'kind'], ['city', 'town'], size(21), 'village', size(16), size(14)],
          14, ['match', ['get', 'kind'], ['city', 'town'], size(24), 'village', size(20), size(16)]] },
      { 'text-color': colours.text, 'text-halo-width': 2.2 }),
    ...(bike ? [symbol('route-number', 'cycle', ['!=', text('ref'), ''], { 'symbol-placement': 'line', 'symbol-spacing': 240, 'text-field': ROUTE_NUMBER, 'text-font': medium, 'text-size': size(14), 'text-offset': [0, -1.05], 'text-max-angle': 40 },
      { 'text-color': ['match', ['get', 'net'], ['icn', 'ncn'], colours.nationalText, 'rcn', colours.regionalText, colours.localText] as Expression }, { minzoom: 9 })] : []),
  ];
}

export interface StyleOptions { kind: MapKind; dark: boolean; /** 1 is normal, follows the reader's font size */ textScale: number }

/** Id of the first label layer, so the planned route can go below all names. */
export const FIRST_LABEL = 'contour-label';

export function mapStyle({ kind, dark: isDark, textScale }: StyleOptions): StyleSpecification {
  const colours = isDark || kind === 'satellite' ? dark : light, bike = kind === 'bike';
  const vector = (name: string, minzoom: number, maxzoom: number): StyleSpecification['sources'][string] =>
    ({ type: 'vector', tiles: [`bike://${name}/{z}/{x}/{y}`], minzoom, maxzoom });
  const satellite = kind === 'satellite';
  return {
    version: 8,
    glyphs: `${location.origin}/fonts/{fontstack}/{range}.pbf`,
    sources: {
      detail: { ...vector('detail', 0, 14), attribution: '© <a href="https://www.openstreetmap.org/copyright" target="_blank" rel="noopener">OpenStreetMap-Mitwirkende</a>' } as StyleSpecification['sources'][string],
      cover: vector('cover', 6, 11),
      ocean: vector('ocean', 0, 14),
      contours: vector('contours', 11, 14),
      terrain: { type: 'raster-dem', tiles: ['bike://terrain/{z}/{x}/{y}'], tileSize: 512, maxzoom: 11, encoding: 'terrarium', attribution: '<a href="https://mapterhorn.com/attribution" target="_blank" rel="noopener">Gelände: Mapterhorn</a>' },
      ...(satellite && { satellite: { type: 'raster', tileSize: 256, maxzoom: 14, tiles: [SATELLITE_TILES], attribution: SATELLITE_CREDIT } }),
    },
    layers: satellite
      ? [{ id: 'photo', type: 'raster', source: 'satellite' }, ...labelLayers(colours, false, textScale)]
      : [...groundLayers(colours), ...roadLayers(colours, bike), ...labelLayers(colours, bike, textScale)],
  };
}

const SATELLITE_TILES = 'https://tiles.maps.eox.at/wmts/1.0.0/s2cloudless-2025_3857/default/GoogleMapsCompatible/{z}/{y}/{x}.jpg';
const SATELLITE_CREDIT = '<a href="https://cloudless.eox.at" target="_blank" rel="noopener">EOxCloudless https://cloudless.eox.at</a> by EOX IT Services GmbH (Contains modified Copernicus Sentinel data 2025), <a href="https://creativecommons.org/licenses/by-nc-sa/4.0/" target="_blank" rel="noopener">CC BY-NC-SA 4.0</a>';
