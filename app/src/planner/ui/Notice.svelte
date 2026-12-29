<script lang="ts">
  // One short message at a time: what happened and what helps.
  import Button from '../../ui/Button.svelte';
  import type { Planner } from '../planner.svelte';
  import { TROUBLES } from '../words';

  let { planner, message = $bindable() }: { planner: Planner; message: string | null } = $props();
  const trouble = $derived.by(() => {
    const [first] = planner.troubles;
    return first && { leg: first[0], ...TROUBLES[first[1]] };
  });
</script>

<div role="status">
  {#if planner.blockedBy}
    <div class="notice"><p>Der Abschnitt daneben ist festgehalten.</p>
      <Button onclick={() => { planner.hold(planner.blockedBy!, false); }}>Lösen</Button>
      <Button look="plain" icon="close" label="Hinweis schließen" onclick={() => (planner.blockedBy = null)} /></div>
  {:else if trouble}
    <div class="notice"><p>{trouble.text}</p>
      {#if trouble.again}<Button onclick={() => planner.tryAgain()}>Erneut versuchen</Button>
      {:else}<Button onclick={() => planner.straighten(trouble.leg, true)}>Gerade Linie ziehen</Button>{/if}</div>
  {:else if message}
    <div class="notice"><p>{message}</p><Button look="plain" icon="close" label="Hinweis schließen" onclick={() => (message = null)} /></div>
  {:else if planner.drawing}
    <div class="notice"><p>Du zeichnest von Hand: gerade Linien von Punkt zu Punkt.</p><Button onclick={() => (planner.drawing = false)}>Fertig</Button></div>
  {/if}
</div>

<style>
  .notice { background: var(--selected); color: var(--on-selected); border-radius: var(--radius); box-shadow: var(--shadow); padding: 0.5rem 0.5rem 0.5rem 1rem; display: flex; flex-wrap: wrap; justify-content: end; align-items: center; gap: 0.6rem; pointer-events: auto; font-size: min(1rem, 23px); }
  p { flex: 1 1 9rem; font-weight: 600; font-size: 0.95em; }
  .notice :global(button) { flex: none; }
  .notice :global(button.plain) { color: inherit; }
</style>
