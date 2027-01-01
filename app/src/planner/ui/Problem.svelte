<script lang="ts">
  // A search that failed says so where it is seen, also on a small phone.
  import Note from '../../ui/Note.svelte';

  let { text }: { text: string } = $props();
</script>

<div {@attach (node) => node.scrollIntoView({ block: 'nearest' })}>
  <Note alert>{text}</Note>
</div>
