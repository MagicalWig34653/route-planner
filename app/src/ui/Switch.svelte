<script lang="ts">
  let { label, hint, checked, onchange }: { label: string; hint?: string; checked: boolean; onchange: (checked: boolean) => void } = $props();
  const id = $props.id();

  /** The switch shows what is true, also when the change was refused. */
  function change({ currentTarget: box }: Event & { currentTarget: HTMLInputElement }) {
    onchange(box.checked);
    box.checked = checked;
  }
</script>

<div>
  <label for={id}>{label}{#if hint}<small id="{id}-hint" class="soft">{hint}</small>{/if}</label>
  <input {id} type="checkbox" role="switch" {checked} aria-describedby={hint ? `${id}-hint` : undefined} onchange={change} />
</div>

<style>
  div { display: flex; align-items: center; justify-content: space-between; gap: 1rem; min-height: var(--tap); }
  label { font-weight: 700; flex: 1; cursor: pointer; }
  small { display: block; font-weight: 400; }
  input { appearance: none; flex: none; position: relative; width: 3.1rem; height: 1.9rem; margin: 0; border-radius: 1rem; background: light-dark(#8fa9ad, #55737a); cursor: pointer; transition: background-color 0.15s; }
  input::before { content: ''; position: absolute; inset: 3px auto 3px 3px; aspect-ratio: 1; border-radius: 50%; background: #fff; transition: translate 0.15s; }
  input::after { content: ''; position: absolute; inset: -0.5rem; }
  input:checked { background: light-dark(#0b7383, #2f9fb0); }
  input:checked::before { translate: 1.2rem 0; }
</style>
