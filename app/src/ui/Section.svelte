<script lang="ts">
  // A titled part of a page.
  import type { Snippet } from 'svelte';

  let { title, hint, children }: { title: string; hint?: string; children: Snippet } = $props();
  const id = $props.id();
</script>

<section aria-labelledby={id}>
  <div>
    <h2 {id}>{title}</h2>
    {#if hint}<p class="soft">{hint}</p>{/if}
  </div>
  {@render children()}
</section>

<style>
  section { display: grid; gap: 0.7rem; padding-top: 0.6rem; }
  h2 { font-size: 1.15rem; }
  div { display: grid; gap: 0.2rem; }
</style>
