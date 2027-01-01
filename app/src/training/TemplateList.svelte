<script lang="ts">
  // The person's own templates. Opening one leads to planning, changing and deleting it.
  import Loaded from '../ui/Loaded.svelte';
  import Note from '../ui/Note.svelte';
  import { loadTemplates } from './api';
  import { calendar } from './calendar.svelte';
  import type { Templates } from './plan';
  import WorkoutCard from './WorkoutCard.svelte';
</script>

{#if calendar.news}<p class="soft" role="status">{calendar.news.text}</p>{/if}
<Loaded load={loadTemplates}>
  {#snippet children({ own }: Templates)}
    {#if own.length}
      <ul aria-label="Deine Vorlagen">{#each own as workout (workout.id)}<li><WorkoutCard {workout} /></li>{/each}</ul>
    {:else}
      <Note icon="bookmark" title="Noch keine eigene Vorlage">Eine Vorlage ist ein Training, das du immer wieder einplanst. Lege hier eine an, oder öffne ein geplantes Training und tippe auf „Als Vorlage sichern“.</Note>
    {/if}
  {/snippet}
</Loaded>

<style>
  ul { display: grid; gap: 0.5rem; }
</style>
