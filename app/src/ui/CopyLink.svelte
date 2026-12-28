<script lang="ts">
  // A link to hand over.
  import Button from './Button.svelte';
  import Field from './Field.svelte';

  let { link, hint }: { link: string; hint: string } = $props();
  let copied = $state(false);

  async function copy() {
    await navigator.clipboard.writeText(link);
    copied = true;
  }
</script>

<Field label="Link" {hint} value={link} readonly onfocus={(event) => event.currentTarget.select()} />
<div>
  <Button look="main" icon={copied ? 'check' : 'copy'} onclick={copy}>{copied ? 'Kopiert' : 'Kopieren'}</Button>
  {#if 'share' in navigator}<Button icon="share" onclick={() => navigator.share({ url: link }).catch(() => {})}>Teilen</Button>{/if}
</div>

<style>
  div { display: grid; grid-auto-flow: column; grid-auto-columns: 1fr; gap: 0.6rem; }
</style>
