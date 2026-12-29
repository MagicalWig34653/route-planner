<script lang="ts">
  import 'maplibre-gl/dist/maplibre-gl.css';
  import { AttributionControl, Map as MapLibre, ScaleControl } from 'maplibre-gl';
  import { onMount } from 'svelte';
  import { MediaQuery } from 'svelte/reactivity';
  import type { Manifest } from '../data/manifest';
  import { mapStyle, type MapKind } from './style';
  import { registerTiles } from './tiles';

  interface Props { manifest: Manifest; kind: MapKind; onready?: (map: MapLibre) => void; /** west, south, east, north: a map of its own that shows this and leaves the planner's view alone */ shows?: [number, number, number, number] }
  let { manifest, kind, onready, shows }: Props = $props();
  let element: HTMLDivElement;
  let map: MapLibre | undefined = $state.raw();
  const dark = new MediaQuery('prefers-color-scheme: dark');
  let ready = $state(false);
  const VIEW = 'map-view';

  /** Map names grow with the text size chosen on the device. */
  const textScale = () => Math.min(2, Math.max(1, parseFloat(getComputedStyle(document.documentElement).fontSize) / 17));

  function startView() {
    try {
      const [lon, lat, zoom] = JSON.parse(localStorage.getItem(VIEW) ?? '');
      return { center: [lon, lat] as [number, number], zoom: zoom as number };
    } catch {
      return { center: [10.45, 51.2] as [number, number], zoom: 5.4 };
    }
  }

  onMount(() => {
    registerTiles(manifest);
    const created = new MapLibre({
      container: element, ...(shows ? { bounds: shows, fitBoundsOptions: { padding: 36, maxZoom: 15 } } : startView()), style: mapStyle({ kind, dark: dark.current, textScale: textScale() }),
      attributionControl: false, dragRotate: false, pitchWithRotate: false, touchPitch: false, maxZoom: 18, minZoom: 3,
      locale: { 'Map.Title': 'Karte', 'AttributionControl.ToggleAttribution': 'Quellen anzeigen' },
    });
    created.touchZoomRotate.disableRotation();
    created.addControl(new AttributionControl({ compact: true }), 'bottom-right');
    // The sources fold up on the first tap, as they do on the first move, so that they never lie over a point.
    created.once('click', () => element.querySelector('.maplibregl-ctrl-attrib')?.classList.remove('maplibregl-compact-show'));
    created.addControl(new ScaleControl({ maxWidth: 90 }), 'bottom-left');
    created.on('moveend', () => {
      if (shows) return;
      const { lng, lat } = created.getCenter();
      try {
        localStorage.setItem(VIEW, JSON.stringify([+lng.toFixed(5), +lat.toFixed(5), +created.getZoom().toFixed(2)]));
      } catch { /* private mode */ }
    });
    created.on('idle', () => (ready = true));
    map = created;
    onready?.(created);
    return () => created.remove();
  });

  let first = true;
  $effect(() => {
    const style = mapStyle({ kind, dark: dark.current, textScale: textScale() });
    if (first) first = false;
    else if (map) {
      ready = false;
      map.setStyle(style, { diff: false });
    }
  });
</script>

<div class="map" data-map={ready ? 'ready' : 'loading'} bind:this={element}></div>

<style>
  .map { position: absolute; inset: 0; isolation: isolate; background: var(--fill); }
  .map :global(canvas:focus-visible) { outline: 3px solid var(--focus); outline-offset: -3px; }
  .map :global(.maplibregl-ctrl-bottom-left), .map :global(.maplibregl-ctrl-bottom-right) { bottom: var(--map-bottom, 0); }
  .map :global(.maplibregl-ctrl-bottom-left) { left: var(--map-left, 0); }
  /* On phones the unfolded sources take the whole width, so the scale stands above them. */
  @media (max-width: 759px) { .map:has(:global(.maplibregl-compact-show)) :global(.maplibregl-ctrl-bottom-left) { bottom: calc(var(--map-bottom, 0px) + 1.7rem); } }
  .map :global(.maplibregl-ctrl-scale) { pointer-events: none; } /* a point below it can be tapped */
  .map :global(.maplibregl-ctrl-attrib) { background: color-mix(in srgb, var(--surface) 85%, transparent); color: var(--ink); font: min(0.72rem, 15px) var(--font); }
  .map :global(.maplibregl-ctrl-attrib a) { color: var(--ink); }
  .map :global(.maplibregl-ctrl-attrib.maplibregl-compact) { background-color: var(--surface); }
  .map :global(.maplibregl-ctrl-attrib-button::after) { content: ''; position: absolute; inset: -10px; } /* large enough for a thumb */
  @media (prefers-color-scheme: dark) {
    .map :global(.maplibregl-ctrl-attrib-button) { filter: invert(1); }
  }
  .map :global(.maplibregl-ctrl-scale) { background: color-mix(in srgb, var(--surface) 75%, transparent); border-color: var(--ink); color: var(--ink); font: min(0.72rem, 15px) var(--font); }
</style>
