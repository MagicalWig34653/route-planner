<script lang="ts">
  // The route on its map, or its bare line as long as there is no picture.
  import type { Route } from './kept.svelte';

  let { route }: { route: Pick<Route, 'outline'> & Partial<Pick<Route, 'id' | 'picture'>> } = $props();
  let failed = $state(false);
  const WIDTH = 480, HEIGHT = 320, EDGE = 34;

  const line = $derived.by(() => {
    const squeeze = Math.cos(((route.outline[0]?.[1] ?? 0) * Math.PI) / 180);
    const places = route.outline.map(([lon, lat]) => [lon * squeeze, -lat]);
    const [xs, ys] = [places.map(([x]) => x), places.map(([, y]) => y)];
    const [left, top] = [Math.min(...xs), Math.min(...ys)], [width, height] = [Math.max(...xs) - left, Math.max(...ys) - top];
    const scale = Math.min((WIDTH - 2 * EDGE) / (width || 1e-9), (HEIGHT - 2 * EDGE) / (height || 1e-9));
    return places.map(([x, y]) => `${(WIDTH / 2 + (x - left - width / 2) * scale).toFixed(1)},${(HEIGHT / 2 + (y - top - height / 2) * scale).toFixed(1)}`).join(' ');
  });
</script>

{#if route.picture && !failed}
  <img src="/api/routes/{route.id}/picture?v={route.picture}" alt="" width={WIDTH} height={HEIGHT} loading="lazy" decoding="async" onerror={() => (failed = true)} />
{:else}
  <svg viewBox="0 0 {WIDTH} {HEIGHT}" aria-hidden="true"><polyline points={line} /></svg>
{/if}

<style>
  img, svg { display: block; width: 100%; height: auto; aspect-ratio: 3 / 2; border-radius: 0.8rem; background: var(--fill); object-fit: cover; }
  /* The pictures show the light map. */
  @media (prefers-color-scheme: dark) { img { filter: brightness(0.82); } }
  polyline { fill: none; stroke: var(--accent-text); stroke-width: 7; stroke-linecap: round; stroke-linejoin: round; }
</style>
