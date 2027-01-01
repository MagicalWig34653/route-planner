<script lang="ts">
  // Something to know, or (alert) something that went wrong.
  import type { Snippet } from 'svelte';
  import Icon, { type IconName } from './Icon.svelte';

  let { icon, title, alert = false, children }: { icon?: IconName; title?: string; alert?: boolean; children?: Snippet } = $props();
</script>

<div class={['note', { alert }]} role={alert ? 'alert' : undefined}>
  {#if icon ?? alert}<Icon name={icon ?? 'warning'} />{/if}
  <div>
    {#if title}<strong>{title}</strong>{/if}
    {@render children?.()}
  </div>
</div>

<style>
  .note { display: flex; gap: 0.8rem; align-items: flex-start; padding: 0.85rem 1rem; background: var(--fill); border-radius: var(--radius); font-size: 0.95rem; }
  .note div { display: grid; gap: 0.3rem; flex: 1; overflow-wrap: anywhere; }
  /* On the colour a quiet button has itself. */
  .note :global(button.quiet) { justify-self: start; background: var(--surface); }
  strong { font-size: 1rem; line-height: 1.25; }
  .alert { color: var(--accent-text); font-weight: 700; }
</style>
