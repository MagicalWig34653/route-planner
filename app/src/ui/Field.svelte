<script lang="ts">
  import type { HTMLInputAttributes } from 'svelte/elements';

  interface Props extends HTMLInputAttributes { label: string; hint?: string; error?: string; value?: string | number }
  let { label, hint, error, value = $bindable(''), ...rest }: Props = $props();
  const id = $props.id();
</script>

<div class="field">
  <label for={id}>{label}</label>
  <input {id} bind:value aria-invalid={error ? 'true' : undefined} aria-describedby={hint || error ? `${id}-text` : undefined} {...rest} />
  {#if error || hint}<p id="{id}-text" class={error ? 'error' : 'soft'}>{error || hint}</p>{/if}
</div>

<style>
  .field { display: grid; gap: 0.35rem; }
  label { font-weight: 700; font-size: 0.92rem; }
  input { min-height: 3rem; width: 100%; padding: 0.5rem 0.9rem; border: 2px solid transparent; border-radius: 0.9rem; background: var(--fill); }
  input[aria-invalid] { border-color: var(--accent-text); }
  .error { color: var(--accent-text); font-size: 0.9rem; font-weight: 700; }
</style>
