<script lang="ts" generics="Value extends string">
  // One of several, each with a line of explanation.
  let { label, options, value = $bindable(), disabled = false }: { label: string; options: { value: Value; text: string; hint?: string; disabled?: boolean }[]; value: Value; disabled?: boolean } = $props();
  const name = $props.id();
</script>

<fieldset {disabled}>
  <legend>{label}</legend>
  {#each options as option (option.value)}
    <label>
      <input type="radio" {name} value={option.value} disabled={option.disabled} bind:group={value} />
      <span><b>{option.text}</b>{#if option.hint}<small class="soft">{option.hint}</small>{/if}</span>
    </label>
  {/each}
</fieldset>

<style>
  fieldset { border: 0; margin: 0; padding: 0; display: grid; }
  legend { font-weight: 700; font-size: 0.92rem; padding: 0 0 0.3rem; }
  label { display: flex; align-items: center; gap: 0.8rem; min-height: var(--tap); padding: 0.45rem 0; cursor: pointer; }
  label + label { border-top: 1px solid var(--line); }
  input { flex: none; appearance: none; width: 1.4rem; height: 1.4rem; margin: 0; border: 2px solid var(--ink-soft); border-radius: 50%; }
  input:checked { border: 0.42rem solid light-dark(#0b7383, #2f9fb0); }
  label:has(input:disabled) { opacity: 0.55; cursor: default; }
  small { display: block; }
</style>
