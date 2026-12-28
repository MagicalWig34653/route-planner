<script lang="ts">
  let { label, text, value, max }: { label: string; text: string; value: number; max: number } = $props();
  const id = $props.id();
</script>

<div class="progress">
  <p><b id={id}>{label}</b> <span class="soft">{text}</span></p>
  <div class="bar" role="progressbar" aria-labelledby={id} aria-valuemin="0" aria-valuemax={max} aria-valuenow={value} aria-valuetext={text}><i style:width="{max ? (100 * value) / max : 0}%"></i></div>
</div>

<style>
  .progress { display: grid; gap: 0.5rem; }
  p { display: flex; justify-content: space-between; flex-wrap: wrap; gap: 0 1rem; }
  .bar { height: 0.55rem; border-radius: 1rem; background: var(--fill); overflow: hidden; }
  i { display: block; height: 100%; background: var(--asphalt); transition: width 0.4s; }
</style>
