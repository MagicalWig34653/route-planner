<script lang="ts" generics="Value extends string">
  let { label, options, value, onchange }: { label: string; options: { value: Value; text: string }[]; value: Value; onchange: (value: Value) => void } = $props();
  const name = $props.id();
</script>

<fieldset>
  <legend class="visually-hidden">{label}</legend>
  {#each options as option (option.value)}
    <label>
      <input type="radio" {name} value={option.value} checked={option.value === value} onchange={() => onchange(option.value)} />
      <span>{option.text}</span>
    </label>
  {/each}
</fieldset>

<style>
  fieldset { border: 0; margin: 0; padding: 3px; display: flex; flex-wrap: wrap; background: var(--fill); border-radius: var(--radius-pill); }
  /* Equal shares; a row breaks instead of sticking out when large text leaves no room. */
  label { position: relative; cursor: pointer; flex: 1 1 0; min-width: max-content; }
  input { position: absolute; inset: 0; opacity: 0; margin: 0; width: 100%; height: 100%; cursor: pointer; }
  span { display: grid; place-items: center; min-height: calc(var(--tap) - 4px); padding: 0 0.6rem; border-radius: var(--radius-pill); font-size: 0.92rem; font-weight: 700; text-align: center; }
  input:checked + span { background: var(--chosen); box-shadow: 0 1px 3px #0003; }
  input:focus-visible + span { outline: 3px solid var(--focus); outline-offset: 1px; }
</style>
