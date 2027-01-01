<script lang="ts">
  // The main pages: at the bottom of a phone, at the top on wider screens.
  import Icon, { type IconName } from './Icon.svelte';
  import { location, navigate } from './views.svelte';

  /** docked: at the bottom of a phone. Something else may lie there. */
  let { docked }: { docked: boolean } = $props();
  const TABS: { path: string; text: string; icon: IconName }[] = [
    { path: '/', text: 'Karte', icon: 'map' },
    { path: '/routes', text: 'Routen', icon: 'route' },
    { path: '/training', text: 'Training', icon: 'calendar' },
  ];
</script>

<ul class={{ docked }}>
  {#each TABS as { path, text, icon } (path)}
    <li><a href={path} aria-current={location.path === path ? 'page' : undefined} onclick={(event) => { if (event.metaKey || event.ctrlKey || event.shiftKey) return; event.preventDefault(); if (location.path !== path) navigate(path); }}><Icon name={icon} /><span>{text}</span></a></li>
  {/each}
</ul>

<style>
  ul { display: flex; gap: 0.2rem; }
  li { flex: none; }
  a { display: flex; align-items: center; justify-content: center; gap: 0.5rem; min-height: var(--tap); padding: 0.3rem 0.9rem; border-radius: var(--radius-pill); text-decoration: none; font-weight: 700; color: var(--ink-soft); }
  [aria-current] { color: var(--ink); background: var(--fill); }
  @media (hover: hover) { a:not([aria-current]):hover { background: var(--fill); } }
  @media (max-width: 759px) {
    .docked { position: fixed; z-index: 2; inset: auto 0 0; gap: 0; padding: 0.3rem 0.5rem calc(0.3rem + env(safe-area-inset-bottom)); background: var(--surface); border-top: 1px solid var(--line); }
    .docked li { flex: 1; }
    .docked a { flex-direction: column; gap: 0.1rem; font-size: min(0.8rem, 20px); padding: 0.3rem; }
    .docked [aria-current] { background: none; color: var(--accent-text); }
  }
</style>
