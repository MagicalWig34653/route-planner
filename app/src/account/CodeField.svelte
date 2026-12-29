<script lang="ts">
  // Six digits. One field, so that pasting and filling in by the system work everywhere.
  let { label, value = $bindable(''), error }: { label: string; value?: string; error?: string } = $props();
  const id = $props.id();
</script>

<div>
  <label for={id}>{label}</label>
  <input {id} bind:value inputmode="numeric" autocomplete="one-time-code" maxlength="7" pattern="[0-9 ]*" placeholder="000000" required aria-invalid={error ? 'true' : undefined} aria-describedby={error ? `${id}-error` : undefined} />
  {#if error}<p id="{id}-error">{error}</p>{/if}
</div>

<style>
  div { display: grid; gap: 0.35rem; }
  label { font-weight: 700; font-size: 0.92rem; }
  input { min-height: 3.6rem; width: 100%; padding: 0 0.9rem; border: 2px solid transparent; border-radius: 0.9rem; background: var(--fill); font-size: min(1.6rem, 8vw); font-weight: 800; letter-spacing: 0.35em; font-variant-numeric: tabular-nums; }
  input::placeholder { color: var(--ink-soft); opacity: 0.35; }
  input[aria-invalid] { border-color: var(--accent-text); }
  p { color: var(--accent-text); font-size: 0.9rem; font-weight: 700; }
</style>
