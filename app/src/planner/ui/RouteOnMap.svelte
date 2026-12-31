<script lang="ts">
  // Draws the plan on the map and turns taps and drags into changes. Has no picture of its own.
  import { Marker, type GeoJSONSource, type LngLatLike, type Map as MapLibre } from 'maplibre-gl';
  import type { Feature, FeatureCollection } from 'geojson';
  import { onMount } from 'svelte';
  import { FIRST_LABEL, SURFACE_DASH } from '../../map/style';
  import type { Planner } from '../planner.svelte';
  import type { Round } from '../rounds.svelte';
  import { nearestSpot, placeAt, stretches } from '../route';
  import type { Coordinate, LonLat } from '../types';

  let { map, planner, proposal = null }: { map: MapLibre; planner: Planner; /** a round to look at, not part of the plan */ proposal?: Round | null } = $props();
  const SOURCES = ['plan', 'plan-exits', 'plan-pull', 'plan-proposal'] as const;
  const RED = '#c9381c', EXIT = '#6a35c9', BIG = '#ffc21a', PROPOSED = '#0b4fa0';
  /** px around the line that still count as tapping it. */
  const LINE_REACH = 16;
  /** Time in which a second tap means zooming. */
  const DOUBLE_TAP_MS = 260;
  const DOUBLE_TAP_REACH = 40;

  const lonLat = (line: Coordinate[]) => line.map(([lon, lat]) => [lon, lat]);
  const feature = (coordinates: number[][], properties: Record<string, unknown> = {}): Feature => ({ type: 'Feature', properties, geometry: { type: 'LineString', coordinates } });
  const collection = (features: Feature[]): FeatureCollection => ({ type: 'FeatureCollection', features });

  const routeData = $derived.by(() => {
    const { route, selection, plan } = planner;
    if (route.coordinates.length < 2) return collection([]);
    const big = (from: number, to: number) => planner.bigRoads.some((road) => from >= road.from && to <= road.to);
    const features = stretches(route).filter(({ start, last }) => last > start)
      .map(({ start, last, from, to, surface, bigRoad, pending = false }) => feature(lonLat(route.coordinates.slice(start, last + 1)), { surface, big: bigRoad && big(from, to), pending }));
    const chosen = selection?.what === 'leg' ? plan.legs.findIndex(({ id }) => id === selection.id) : -1;
    if (chosen >= 0) features.push(feature(lonLat(route.coordinates.slice(route.legStarts[chosen], route.legEnds[chosen] + 1)), { chosen: true }));
    return collection(features);
  });
  const exitData = $derived(collection(Array.isArray(planner.exits) ? planner.exits.map(({ line }) => feature(lonLat(line.coordinates))) : []));
  let pulled: LonLat[] = $state.raw([]);
  const pullData = $derived(collection(pulled.length > 1 ? [feature(pulled)] : []));
  const proposalData = $derived(collection(proposal ? proposal.lines.map(([, line]) => feature(lonLat(line.coordinates))) : []));

  function draw() {
    if (!map.getSource('plan')) {
      for (const id of SOURCES) map.addSource(id, { type: 'geojson', data: collection([]), tolerance: 0.2 });
      const width = (at9: number, at16: number) => ['interpolate', ['linear'], ['zoom'], 9, at9, 16, at16] as never;
      const line = (id: string, source: string, filter: unknown, paint: object, cap: 'round' | 'butt' = 'round') =>
        map.addLayer({ id, type: 'line', source, ...(filter ? { filter: filter as never } : {}), layout: { 'line-cap': cap, 'line-join': 'round' }, paint }, map.getLayer(FIRST_LABEL) ? FIRST_LABEL : undefined);
      const ready = ['all', ['has', 'surface'], ['!', ['get', 'pending']]];
      line('plan-chosen', 'plan', ['has', 'chosen'], { 'line-color': '#0b6bcb', 'line-width': width(14, 24), 'line-opacity': 0.55 });
      line('plan-big-edge', 'plan', ['==', ['get', 'big'], true], { 'line-color': '#3d2c00', 'line-width': width(14, 22) });
      line('plan-big', 'plan', ['==', ['get', 'big'], true], { 'line-color': BIG, 'line-width': width(11, 19) });
      line('plan-edge', 'plan', ready, { 'line-color': '#fff', 'line-width': width(6.5, 12) });
      line('plan-line', 'plan', ready, { 'line-color': RED, 'line-width': width(4.5, 9) });
      for (const [surface, dash] of Object.entries(SURFACE_DASH)) {
        if (dash) line(`plan-${surface}`, 'plan', ['all', ready, ['==', ['get', 'surface'], surface]], { 'line-color': '#fff', 'line-width': width(1.8, 4), 'line-dasharray': dash.map((part) => part * 1.5) }, surface === 'unknown' ? 'round' : 'butt');
      }
      line('plan-pending', 'plan', ['==', ['get', 'pending'], true], { 'line-color': RED, 'line-width': width(3, 5), 'line-dasharray': [1, 1.5], 'line-opacity': 0.8 }, 'butt');
      line('plan-exit-edge', 'plan-exits', null, { 'line-color': '#fff', 'line-width': width(4.5, 7) });
      line('plan-exit', 'plan-exits', null, { 'line-color': EXIT, 'line-width': width(3, 5), 'line-dasharray': [1.6, 1] }, 'butt');
      line('plan-pull', 'plan-pull', null, { 'line-color': RED, 'line-width': width(3, 5), 'line-dasharray': [1, 1.5] }, 'butt');
      line('plan-proposal-edge', 'plan-proposal', null, { 'line-color': '#fff', 'line-width': width(7, 12) });
      line('plan-proposal', 'plan-proposal', null, { 'line-color': PROPOSED, 'line-width': width(4.5, 9) });
    }
    (map.getSource('plan') as GeoJSONSource).setData(routeData);
    (map.getSource('plan-exits') as GeoJSONSource).setData(exitData);
    (map.getSource('plan-pull') as GeoJSONSource).setData(pullData);
    (map.getSource('plan-proposal') as GeoJSONSource).setData(proposalData);
  }
  // A new map look starts without our lines.
  let styled = $state(0);
  $effect(() => {
    void styled;
    void [routeData, exitData, pullData, proposalData];
    if (map.style?._loaded) draw();
  });

  // ---- points ----
  const markers = new Map<string, { marker: Marker; button: HTMLButtonElement }>();
  /** Where a point shows: on the way next to it, or exactly where it was put when lines were drawn by hand. */
  function shownAt(i: number): LonLat {
    const { plan, lines } = planner;
    const after = plan.legs[i], before = plan.legs[i - 1];
    for (const [leg, end] of [[after, 0], [before, -1]] as const) {
      const place = leg?.kind === 'routed' ? lines.get(leg.id)?.coordinates.at(end) : undefined;
      if (place) return [place[0], place[1]];
    }
    return plan.points[i].at;
  }

  /** The point under the finger. Nothing else may move it. */
  let lifted: string | null = null;

  function makeMarker(id: string) {
    const button = document.createElement('button');
    button.type = 'button';
    button.className = 'route-point';
    const marker = new Marker({ element: button, draggable: true }).setLngLat([0, 0]);
    const index = () => planner.plan.points.findIndex((point) => point.id === id);
    let moved = false;
    marker.on('dragstart', () => { moved = true; lifted = id; button.classList.add('lifted'); });
    marker.on('drag', () => {
      const { points, closed } = planner.plan, i = index(), n = points.length, { lng, lat } = marker.getLngLat();
      const beside = [i > 0 ? points[i - 1] : closed ? points[n - 1] : undefined, i < n - 1 ? points[i + 1] : closed ? points[0] : undefined];
      pulled = [beside[0]?.at, [lng, lat] as LonLat, beside[1]?.at].filter((place) => place !== undefined);
    });
    marker.on('dragend', () => {
      const { lng, lat } = marker.getLngLat();
      pulled = [];
      lifted = null;
      button.classList.remove('lifted');
      if (!planner.move(id, [lng, lat])) marker.setLngLat(shownAt(index()));
      setTimeout(() => (moved = false));
    });
    button.addEventListener('click', (event) => {
      event.stopPropagation();
      if (!moved) planner.selection = { what: 'point', id };
    });
    // The same with the arrow keys: the point moves when they rest.
    let resting: ReturnType<typeof setTimeout> | undefined;
    button.addEventListener('keydown', (event) => {
      const step = { ArrowLeft: [-1, 0], ArrowRight: [1, 0], ArrowUp: [0, -1], ArrowDown: [0, 1] }[event.key];
      if (!step) return;
      event.preventDefault();
      event.stopPropagation();
      const { x, y } = map.project(marker.getLngLat()), far = event.shiftKey ? 40 : 8;
      marker.setLngLat(map.unproject([x + step[0] * far, y + step[1] * far]));
      lifted = id;
      clearTimeout(resting);
      resting = setTimeout(() => {
        const { lng, lat } = marker.getLngLat();
        lifted = null;
        if (index() >= 0 && !planner.move(id, [lng, lat])) marker.setLngLat(shownAt(index()));
      }, 700);
    });
    button.setAttribute('aria-description', 'Mit den Pfeiltasten verschieben');
    return { marker: marker.addTo(map), button };
  }

  $effect(() => {
    const { plan, selection } = planner;
    void planner.lines;
    for (const [id, { marker }] of markers) {
      if (plan.points.some((point) => point.id === id)) continue;
      marker.remove();
      markers.delete(id);
    }
    plan.points.forEach(({ id, at }, i) => {
      if (!markers.has(id)) markers.set(id, makeMarker(id));
      const { marker, button } = markers.get(id)!, name = planner.nameOf(at);
      if (id !== lifted) marker.setLngLat(shownAt(i));
      button.dataset.number = String(i + 1);
      button.setAttribute('aria-label', `Punkt ${i + 1}${name ? `, ${name}` : ''}`);
      button.setAttribute('aria-pressed', String(selection?.what === 'point' && selection.id === id));
    });
  });

  /** A dot that is not a point of the route: the marked place in the profile or a search result. */
  function dot(className: string) {
    const element = document.createElement('div');
    element.className = className;
    const marker = new Marker({ element });
    return (at: LngLatLike | null) => (at ? marker.setLngLat(at).addTo(map) : marker.remove());
  }
  const showMarked = dot('route-marked'), showPlace = dot('route-place');
  $effect(() => {
    const at = planner.marked === null ? null : placeAt(planner.route, planner.marked);
    showMarked(at && [at[0], at[1]]);
  });
  $effect(() => { showPlace(planner.selection?.what === 'place' ? planner.selection.at : null); });
  const showStart = dot('route-marked'), showStop = dot('route-place');
  $effect(() => {
    showStart(proposal ? proposal.plan.points[0].at : null);
    showStop(proposal?.stop ? [proposal.stop.lon, proposal.stop.lat] : null);
  });

  // ---- taps ----
  onMount(() => {
    let waiting: { timer: ReturnType<typeof setTimeout>; at: { x: number; y: number }; go: () => void } | undefined;
    const tap = ({ lng, lat }: { lng: number; lat: number }) => {
      // While a proposal is shown, a tap would change the plan behind it.
      if (proposal) return;
      if (planner.selection) { planner.selection = null; return; }
      const at: LonLat = [lng, lat];
      if (planner.plan.legs.length) {
        const spot = nearestSpot(planner.route, at), a = map.project([spot.at[0], spot.at[1]]), b = map.project(at);
        if (Math.hypot(a.x - b.x, a.y - b.y) < LINE_REACH) {
          planner.selection = { what: 'leg', id: planner.plan.legs[spot.leg].id, at };
          return;
        }
      }
      planner.add(at);
    };
    const click = ({ lngLat, point: at }: { lngLat: { lng: number; lat: number }; point: { x: number; y: number } }) => {
      const before = waiting;
      if (before) {
        clearTimeout(before.timer);
        waiting = undefined;
        if (Math.hypot(at.x - before.at.x, at.y - before.at.y) < DOUBLE_TAP_REACH) return;
        before.go(); // somewhere else: two quick taps, not one double tap
      }
      const go = () => { waiting = undefined; tap(lngLat); };
      waiting = { timer: setTimeout(go, DOUBLE_TAP_MS), at, go };
    };
    const canvas = map.getCanvas();
    const key = (event: KeyboardEvent) => { if (event.key === 'Enter') tap(map.getCenter()); };
    const style = () => styled++;
    const ahead = () => {
      const { lng, lat } = map.getCenter();
      if (map.getZoom() >= 11) planner.prefetch([[lng, lat], [lng, lat]]);
    };
    canvas.setAttribute('aria-label', 'Karte. Pfeiltasten verschieben sie, Enter setzt einen Punkt in die Mitte.');
    canvas.addEventListener('keydown', key);
    map.on('click', click);
    map.on('style.load', style);
    map.on('moveend', ahead);
    style();
    ahead();
    return () => {
      clearTimeout(waiting?.timer);
      canvas.removeEventListener('keydown', key);
      map.off('click', click);
      map.off('style.load', style);
      map.off('moveend', ahead);
      for (const { marker } of markers.values()) marker.remove();
      showMarked(null);
      showPlace(null);
      showStart(null);
      showStop(null);
    };
  });
</script>

<style>
  :global(.route-point) { width: 2.75rem; height: 2.75rem; padding: 0; border: 0; background: none; cursor: grab; touch-action: none; }
  :global(.route-point)::before { content: attr(data-number); display: grid; place-items: center; width: 1.95rem; height: 1.95rem; margin: 0.4rem; border-radius: 50%; border: 2.5px solid #fff; background: #c9381c; color: #fff; font: 800 0.92rem/1 var(--font); box-shadow: 0 1px 5px #0006; transition: scale 0.12s; }
  :global(.route-point[aria-pressed='true'])::before { background: #0b4fa0; }
  :global(.route-point.lifted)::before { scale: 1.35; }
  :global(.route-marked) { width: 1.2rem; height: 1.2rem; border-radius: 50%; background: #fff; border: 5px solid #c9381c; box-shadow: 0 1px 5px #0006; pointer-events: none; }
  :global(.route-place) { pointer-events: none; }
  :global(.route-place)::before { content: ''; position: absolute; left: -0.85rem; bottom: 0.35rem; width: 1.7rem; height: 1.7rem; border-radius: 50% 50% 50% 0; rotate: -45deg; background: #0b4fa0; border: 3px solid #fff; box-shadow: 0 1px 5px #0006; }
</style>
