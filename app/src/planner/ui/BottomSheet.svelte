<script lang="ts">
  // The panel on phones. Drag it by its handle or tap the handle.
  import type { Snippet } from 'svelte';

  let { first, more, visible = $bindable(0), high = $bindable(false), most }: { first: Snippet; more: Snippet; /** share of the screen the resting panel may take; the rest of it scrolls */ most?: number; /** px that cover the map */ visible?: number; high?: boolean } = $props();
  let low = $state(false), firstHeight = $state(0), sheetHeight = $state(0), gripHeight = $state(0), pull = $state(0), scroller: HTMLDivElement;
  let start = $state<{ y: number; moved: boolean } | null>(null);
  const LOW = 150;
  // Search field, map buttons and a message stand above the resting panel; a small phone must keep room for them.
  const ABOVE = 180;

  // With very large text the map keeps a third of the screen; the rest of the panel is a pull away.
  const largeText = parseFloat(getComputedStyle(document.documentElement).fontSize) > 24;
  const middle = $derived(Math.min(gripHeight + firstHeight, sheetHeight, innerHeight - ABOVE, largeText ? innerHeight * 0.6 : Infinity, most ? innerHeight * most : Infinity));
  const capped = $derived(!!most || gripHeight + firstHeight > innerHeight - ABOVE);
  const scrolls = $derived(high || capped);
  const rest = $derived(high ? sheetHeight : low ? Math.min(LOW, middle) : middle);
  const shown = $derived(Math.max(Math.min(LOW, middle), Math.min(sheetHeight, rest - pull)));
  $effect(() => { if (!start && !high) visible = rest; });
  $effect(() => { if (!scrolls) scroller.scrollTop = 0; });

  function down(event: PointerEvent) {
    (event.currentTarget as HTMLElement).setPointerCapture(event.pointerId);
    start = { y: event.clientY, moved: false };
  }
  function move(event: PointerEvent) {
    if (!start) return;
    pull = event.clientY - start.y;
    if (Math.abs(pull) > 6) start.moved = true;
  }
  function up() {
    if (!start) return;
    if (start.moved) {
      const stops = [Math.min(LOW, middle), middle, sheetHeight], fling = shown - Math.sign(pull) * 40;
      const nearest = stops.reduce((best, stop) => (Math.abs(stop - fling) < Math.abs(best - fling) ? stop : best));
      high = nearest === sheetHeight;
      low = !high && nearest !== middle;
    }
    start = null;
    pull = 0;
  }
  // The first position is where the panel belongs, only later ones are movements.
  let settled = $state(false);
  $effect(() => {
    if (sheetHeight && firstHeight) requestAnimationFrame(() => requestAnimationFrame(() => (settled = true)));
  });

  let dragged = false;
  function toggle() {
    if (dragged) return;
    if (low) low = false;
    else high = !high;
  }
</script>

<section class={['sheet', { still: start || !settled, high }]} style:translate="0 {sheetHeight - shown}px" style:visibility={sheetHeight ? null : 'hidden'} bind:clientHeight={sheetHeight} aria-label="Strecke">
  <button class="grip" type="button" bind:offsetHeight={gripHeight} aria-expanded={high}
    onpointerdown={(event) => { dragged = false; down(event); }} onpointermove={move} onpointerup={() => { dragged = start?.moved ?? false; up(); }} onpointercancel={up} onclick={toggle}>{high ? 'Weniger anzeigen' : 'Mehr anzeigen'}</button>
  <!-- A panel that rests lower than its content is scrolled: what hangs below the screen is the rest of it. -->
  <div class={['scroller', { scrolls }]} style:flex={capped && !high ? `0 0 ${shown - gripHeight}px` : null} bind:this={scroller}>
    <div class="first" bind:offsetHeight={firstHeight}>{@render first()}</div>
    <div class="more" inert={!high}>{@render more()}</div>
  </div>
</section>

<style>
  .sheet { position: absolute; inset: auto 0 0; height: calc(100dvh - 5rem - env(safe-area-inset-top)); transition: translate 0.25s ease-out; background: var(--surface); border-radius: 1.8rem 1.8rem 0 0; box-shadow: var(--shadow-sheet); display: flex; flex-direction: column; }
  .sheet.high { z-index: 3; }
  .sheet.still { transition: none; }
  .grip { flex: none; padding: 13px 0 0.3rem; border: 0; background: none; color: var(--ink-soft); font-size: min(0.85rem, 20px); font-weight: 600; line-height: 1.2; touch-action: none; cursor: grab; position: relative; }
  .grip::before { content: ''; position: absolute; left: calc(50% - 1.2rem); top: 6px; width: 2.4rem; height: 5px; border-radius: 3px; background: var(--ink); opacity: 0.35; }
  .grip::after { content: ''; position: absolute; inset: -0.4rem 0 -0.4rem; }
  .scroller { flex: 1; min-height: 0; overflow: hidden; }
  .scroller.scrolls { overflow: auto; overscroll-behavior: contain; }
  .first, .more { display: grid; gap: 0.6rem; padding: 0 1.1rem 0.9rem; }
  .first { padding-bottom: calc(0.9rem + env(safe-area-inset-bottom)); }
  @media (max-height: 46rem) { .first { gap: 0.45rem; padding-bottom: calc(0.6rem + env(safe-area-inset-bottom)); } } /* short screens: room for the map */
  .more { padding-bottom: calc(1.4rem + env(safe-area-inset-bottom)); }
</style>
