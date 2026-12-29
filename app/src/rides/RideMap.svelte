<script lang="ts">
  // The course of a ride on a map of its own, with the meeting points.
  import { Marker, type GeoJSONSource, type Map as MapLibre } from 'maplibre-gl';
  import { onDestroy } from 'svelte';
  import { loadManifest } from '../data/manifest';
  import BikeMap from '../map/BikeMap.svelte';
  import { FIRST_LABEL } from '../map/style';
  import type { LonLat } from '../planner/types';
  import { settings } from '../settings.svelte';
  import Note from '../ui/Note.svelte';

  export interface Mark { at: LonLat; text: string; you?: boolean }
  interface Props { long: LonLat[]; short?: LonLat[]; way?: LonLat[]; marks: Mark[]; /** a tap on the map */ onpick?: (at: LonLat) => void }
  let { long, short, way, marks, onpick }: Props = $props();
  let map: MapLibre | undefined = $state.raw();
  let styled = $state(0);

  const bounds = (): [number, number, number, number] => {
    const lons = long.map(([lon]) => lon), lats = long.map(([, lat]) => lat);
    return [Math.min(...lons), Math.min(...lats), Math.max(...lons), Math.max(...lats)];
  };
  const loading = loadManifest();

  const line = (coordinates: LonLat[] | undefined, kind: string) => (coordinates && coordinates.length > 1 ? [{ type: 'Feature' as const, properties: { kind }, geometry: { type: 'LineString' as const, coordinates } }] : []);
  $effect(() => {
    void styled;
    const data = { type: 'FeatureCollection' as const, features: [...line(long, 'long'), ...line(short, 'short'), ...line(way, 'way')] };
    if (!map?.style?._loaded) return;
    if (!map.getSource('ride')) {
      map.addSource('ride', { type: 'geojson', data });
      const below = map.getLayer(FIRST_LABEL) ? FIRST_LABEL : undefined;
      const add = (id: string, kind: string, paint: object) => map!.addLayer({ id, type: 'line', source: 'ride', filter: ['==', ['get', 'kind'], kind], layout: { 'line-join': 'round' }, paint }, below);
      add('ride-edge', 'long', { 'line-color': '#fff', 'line-width': 8 });
      add('ride-long', 'long', { 'line-color': '#c9381c', 'line-width': 5 });
      add('ride-short-edge', 'short', { 'line-color': '#fff', 'line-width': 6 });
      add('ride-short', 'short', { 'line-color': '#00606e', 'line-width': 4, 'line-dasharray': [2, 1] });
      add('ride-way-edge', 'way', { 'line-color': '#fff', 'line-width': 6 });
      add('ride-way', 'way', { 'line-color': '#0b4fa0', 'line-width': 4, 'line-dasharray': [1, 1] });
    }
    (map.getSource('ride') as GeoJSONSource).setData(data);
  });

  let shown: Marker[] = [];
  $effect(() => {
    for (const marker of shown) marker.remove();
    if (!map) return;
    shown = marks.map(({ at, text, you }) => {
      const element = document.createElement('div');
      element.className = you ? 'ride-mark you' : 'ride-mark';
      element.textContent = text;
      return new Marker({ element }).setLngLat(at).addTo(map!);
    });
  });

  $effect(() => {
    if (!map || !onpick) return;
    const pick = ({ lngLat }: { lngLat: { lng: number; lat: number } }) => onpick!([lngLat.lng, lngLat.lat]);
    map.on('click', pick);
    return () => void map!.off('click', pick);
  });
  onDestroy(() => { for (const marker of shown) marker.remove(); });

  function ready(created: MapLibre) {
    map = created;
    created.on('style.load', () => styled++);
    created.on('load', () => styled++);
  }
</script>

{#await loading}
  <div class="empty" role="status">Karte wird geladen …</div>
{:then manifest}
  <BikeMap {manifest} kind={settings.map} shows={bounds()} onready={ready} />
{:catch}
  <div class="empty"><Note alert>Die Karte lädt nicht. Prüfe deine Internetverbindung.</Note></div>
{/await}

<style>
  .empty { height: 100%; display: grid; place-items: center; background: var(--fill); padding: 1rem; }
  :global(.ride-mark) { padding: 0.15rem 0.55rem; border-radius: 1rem; border: 2px solid #fff; background: #c9381c; color: #fff; font: 800 0.8rem/1.4 var(--font); white-space: nowrap; box-shadow: 0 1px 5px #0006; }
  :global(.ride-mark.you) { background: #0b4fa0; z-index: 1; }
</style>
