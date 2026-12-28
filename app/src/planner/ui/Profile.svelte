<script lang="ts">
  // Height profile. Pointing at it marks the place on the map and offers ways out from there.
  import type { Planner } from '../planner.svelte';
  import { stretches } from '../route';
  import { kilometres, length, metres, SURFACES } from '../words';

  let { planner }: { planner: Planner } = $props();
  let box: HTMLDivElement;
  const WIDTH = 1000, HEIGHT = 100, COLUMNS = 320;

  const profile = $derived(planner.profile!);
  const total = $derived(profile.route.length);
  /** Flat country should look flat: the picture never shows less than 80 m of height. */
  const scale = $derived.by(() => {
    let low = Infinity, high = -Infinity;
    for (const height of profile.heights) { low = Math.min(low, height); high = Math.max(high, height); }
    const missing = Math.max(0, 80 - (high - low)) / 2;
    return { low, high, bottom: low - missing, span: high - low + 2 * missing };
  });
  const heightAt = (along: number) => profile.heights[Math.min(profile.heights.length - 1, Math.max(0, Math.round(along / profile.step)))];
  const y = (height: number) => HEIGHT - 6 - ((height - scale.bottom) / scale.span) * (HEIGHT - 12);
  const line = $derived(Array.from({ length: COLUMNS + 1 }, (_, i) => `${((i / COLUMNS) * WIDTH).toFixed(1)},${y(heightAt((i / COLUMNS) * total)).toFixed(1)}`).join(' '));
  const marked = $derived(planner.marked);
  const surface = $derived.by(() => {
    if (marked === null) return null;
    const { surface, text } = SURFACES.find((s) => s.surface === stretches(profile.route).find((part) => marked <= part.to)?.surface) ?? { surface: 'unknown', text: 'unbekannt' };
    return surface === 'unknown' ? `Belag ${text}` : text;
  });

  function point(event: PointerEvent) {
    const { left, width } = box.getBoundingClientRect();
    planner.marked = Math.min(1, Math.max(0, (event.clientX - left) / width)) * total;
  }
  function down(event: PointerEvent) {
    box.setPointerCapture(event.pointerId);
    point(event);
  }
  const done = () => planner.marked !== null && void planner.findExits(planner.marked);
</script>

<figure aria-label="Höhenprofil" class={{ old: !planner.finished }}>
  <div class="box" bind:this={box} role="presentation" onpointerdown={down} onpointermove={(event) => box.hasPointerCapture(event.pointerId) && point(event)} onpointerup={done} onpointercancel={done}>
    <svg viewBox="0 0 {WIDTH} {HEIGHT}" preserveAspectRatio="none" aria-hidden="true">
      <polygon points="0,{HEIGHT} {line} {WIDTH},{HEIGHT}" />
      <polyline points={line} />
      {#if marked !== null}<line x1={(marked / total) * WIDTH} x2={(marked / total) * WIDTH} y1="0" y2={HEIGHT} />{/if}
    </svg>
    <input type="range" min="0" max={total} step="100" value={marked ?? 0} aria-label="Stelle auf der Strecke"
      aria-valuetext={marked === null ? 'keine Stelle gewählt' : `Kilometer ${kilometres(marked)}, ${metres(heightAt(marked))} hoch, ${surface}`}
      oninput={(event) => (planner.marked = Number(event.currentTarget.value))} onchange={done} />
  </div>
  <figcaption class="soft">
    {#if marked === null}<span>{metres(scale.low)} bis {metres(scale.high)} hoch</span><span>Tippe eine Stelle an</span>
    {:else}<span>bei {length(marked)}</span><span>{metres(heightAt(marked))} hoch, {surface}</span>{/if}
  </figcaption>
</figure>

<style>
  figure { transition: opacity 0.2s; }
  .old { opacity: 0.4; pointer-events: none; }
  .box { position: relative; touch-action: none; cursor: crosshair; }
  svg { display: block; width: 100%; height: 3.4rem; }
  polygon { fill: var(--asphalt); opacity: 0.15; }
  polyline { fill: none; stroke: var(--asphalt); stroke-width: 2; vector-effect: non-scaling-stroke; }
  line { stroke: var(--action); stroke-width: 2.5; vector-effect: non-scaling-stroke; }
  input { position: absolute; inset: 0; width: 100%; height: 100%; margin: 0; opacity: 0; pointer-events: none; }
  .box:has(input:focus-visible) { outline: 3px solid var(--focus); outline-offset: 2px; border-radius: 0.3rem; }
  figcaption { display: flex; justify-content: space-between; gap: 1rem; margin-top: 0.2rem; font-size: 0.82rem; font-variant-numeric: tabular-nums; }
</style>
