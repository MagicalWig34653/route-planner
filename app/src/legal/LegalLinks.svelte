<script lang="ts">
  // Who runs the server and what the app is made of: at the end of every page and of the panel on the map.
  import { follow, location, viewFor, views } from '../ui/views.svelte';

  const here = $derived(viewFor(location.over || location.path)?.title);
</script>

<nav aria-label="Über diesen Server">
  {#each views.filter((view) => view.isOver && view.title !== here) as { path, title } (path)}
    <a href={path} onclick={(event) => follow(event, path)}>{title}</a>
  {/each}
</nav>

<style>
  nav { display: flex; flex-wrap: wrap; justify-content: center; gap: 0 1.4rem; }
  a { display: inline-flex; align-items: center; min-height: var(--tap); color: var(--ink-soft); font-size: 0.9rem; }
</style>
