// A small picture of a route on the map, for lists. Drawn by a map nobody sees.
import { Map as MapLibre } from 'maplibre-gl';
import { mapStyle } from '../map/style';
import type { Coordinate } from '../planner/types';

const WIDTH = 480, HEIGHT = 320, PATIENCE_MS = 20_000;

export function drawPicture(coordinates: Coordinate[]): Promise<Blob | null> {
  const lons = coordinates.map(([lon]) => lon), lats = coordinates.map(([, lat]) => lat);
  const least = (values: number[]) => values.reduce((a, b) => Math.min(a, b)), most = (values: number[]) => values.reduce((a, b) => Math.max(a, b));
  const container = document.createElement('div');
  container.setAttribute('aria-hidden', 'true');
  container.style.cssText = `position: fixed; left: -${WIDTH * 2}px; top: 0; width: ${WIDTH}px; height: ${HEIGHT}px; visibility: hidden;`;
  document.body.append(container);
  const map = new MapLibre({
    container, style: mapStyle({ kind: 'bike', dark: false, textScale: 1 }), interactive: false, attributionControl: false, pixelRatio: 1, fadeDuration: 0, maxZoom: 15,
    canvasContextAttributes: { preserveDrawingBuffer: true },
    bounds: [[least(lons), least(lats)], [most(lons), most(lats)]], fitBoundsOptions: { padding: 34 },
  });
  return new Promise<Blob | null>((resolve) => {
    const timer = setTimeout(() => resolve(null), PATIENCE_MS);
    map.on('load', () => {
      map.addSource('route', { type: 'geojson', data: { type: 'Feature', properties: {}, geometry: { type: 'LineString', coordinates: coordinates.map(([lon, lat]) => [lon, lat]) } } });
      for (const [id, color, width] of [['edge', '#ffffff', 8], ['line', '#c9381c', 5]] as const) {
        map.addLayer({ id, type: 'line', source: 'route', layout: { 'line-cap': 'round', 'line-join': 'round' }, paint: { 'line-color': color, 'line-width': width } });
      }
      map.once('idle', () => map.getCanvas().toBlob((picture) => { clearTimeout(timer); resolve(picture); }, 'image/jpeg', 0.82));
    });
  }).finally(() => {
    map.remove();
    container.remove();
  });
}
