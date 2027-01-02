<script lang="ts">
  // A search on the server takes up to a minute: something moves, and it can be given up.
  import Button from '../../ui/Button.svelte';

  let { text, oncancel }: { text: string; oncancel: () => void } = $props();
</script>

<!-- into view: on a phone it would start below the edge -->
<div class="searching" {@attach (node) => node.scrollIntoView({ block: 'nearest' })}>
  <span class="spinner" aria-hidden="true"></span>
  <p role="status">{text}</p>
  <Button look="plain" icon="close" onclick={oncancel}>Suche abbrechen</Button>
</div>

<style>
  .searching { display: flex; flex-wrap: wrap; align-items: center; gap: 0.6rem; }
  p { flex: 1 1 12rem; }
  .spinner { width: 1.4rem; height: 1.4rem; flex: none; border-radius: 50%; border: 3px solid var(--line); border-top-color: var(--ink); animation: turn 0.9s linear infinite; }
  @keyframes turn { to { rotate: 360deg; } }
  @media (prefers-reduced-motion: reduce) { .spinner { animation-duration: 4s; } }
</style>
