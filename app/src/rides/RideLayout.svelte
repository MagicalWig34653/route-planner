<script lang="ts">
  // Map above and panel below on phones; the panel beside the map on wider screens.
  import { onMount, type Snippet } from 'svelte';
  import LegalLinks from '../legal/LegalLinks.svelte';
  import Button from '../ui/Button.svelte';
  import { navigate } from '../ui/views.svelte';

  let { title, back = { path: '/', text: 'Karte' }, map, children }: { title: string; back?: { path: string; text: string }; map?: Snippet; children: Snippet } = $props();
  let heading: HTMLHeadingElement;
  $effect(() => {
    document.title = `${title} · Routenplaner`;
    heading.focus({ preventScroll: true });
  });
  onMount(() => () => (document.title = 'Routenplaner'));
</script>

<div class={['ride', { mapped: map }]}>
  {#if map}<div class="map">{@render map()}</div>{/if}
  <div class="panel">
    <nav aria-label="Zurück"><Button look="plain" icon="back" onclick={() => navigate(back.path)}>{back.text}</Button></nav>
    <h1 bind:this={heading} tabindex="-1">{title}</h1>
    {@render children()}
    <LegalLinks />
  </div>
</div>

<style>
  .ride { position: fixed; inset: 0; z-index: 10; background: var(--surface); overflow: auto; }
  .panel { max-width: 34rem; margin: 0 auto; padding: calc(0.6rem + env(safe-area-inset-top)) 1.1rem calc(2rem + env(safe-area-inset-bottom)); display: grid; grid-template-columns: minmax(0, 1fr); gap: 0.85rem; align-content: start; }
  nav { margin: 0 -1rem; display: flex; }
  h1 { font-size: 1.6rem; outline: none; overflow-wrap: anywhere; }
  .map { position: relative; height: 40dvh; min-height: 13rem; }
  .mapped .panel { padding-top: 0.5rem; }
  @media (min-width: 760px) {
    .mapped { overflow: hidden; }
    .mapped .map { position: absolute; inset: 0; height: auto; }
    .mapped .panel { position: absolute; left: 1rem; top: 1rem; bottom: 1rem; width: min(25rem, 46vw); margin: 0; overflow: auto; border-radius: 1.6rem; background: var(--surface); box-shadow: 0 2px 18px light-dark(#0d3b4530, #000000a0); padding: 0.8rem 1.1rem 1.2rem; }
  }
</style>
