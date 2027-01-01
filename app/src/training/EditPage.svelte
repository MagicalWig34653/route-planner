<script lang="ts">
  // The address says what is written: a workout that is there, a new one on a day, or a new template.
  import { location } from '../ui/views.svelte';
  import Editor from './Editor.svelte';

  const asked = $derived(new URLSearchParams(location.hash.slice(1)));
</script>

{#key location.hash}<Editor id={Number(asked.get('id')) || null} day={asked.get('day')} />{/key}
