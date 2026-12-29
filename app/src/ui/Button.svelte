<script lang="ts">
  import type { Snippet } from 'svelte';
  import type { HTMLButtonAttributes } from 'svelte/elements';
  import Icon, { type IconName } from './Icon.svelte';

  interface Props extends HTMLButtonAttributes {
    /** main: the one most likely action of a view. danger: removes something, never the highlighted one. done: says that it happened, with disabled. floating: round button on the map. */
    look?: 'main' | 'quiet' | 'danger' | 'done' | 'plain' | 'floating';
    icon?: IconName;
    /** Name for screen readers and tooltip, needed when there is no text. */
    label?: string;
    children?: Snippet;
  }
  let { look = 'quiet', icon, label, children, ...rest }: Props = $props();
</script>

<button type="button" class={[look, { round: !children }]} aria-label={label} title={label} {...rest}>
  {#if icon}<Icon name={icon} />{/if}
  {@render children?.()}
</button>

<style>
  button {
    min-height: var(--tap); padding: 0.35rem min(1rem, 4vw); border: 0; border-radius: var(--radius-pill);
    display: inline-flex; align-items: center; justify-content: center; gap: 0.5rem;
    overflow-wrap: anywhere; hyphens: auto; /* only where a word is wider than the button, in very large text */
    font-weight: 700; line-height: 1.2; color: var(--ink); background: var(--fill); cursor: pointer; transition: background-color 0.12s;
  }
  button:active, button[aria-pressed='true'] { background: var(--fill-pressed); }
  .round { width: var(--tap); padding: 0; flex: none; }
  .main { background: var(--action); color: var(--on-action); }
  .main:active { background: var(--action-pressed); }
  .danger { color: var(--accent-text); }
  .plain { background: none; }
  /* a button that stays on or off */
  button[aria-checked='true'] { background: var(--selected); color: var(--on-selected); }
  /* On the map, more room for the map counts more than ever larger symbols. */
  .floating.round { --size: min(var(--tap), 60px); width: var(--size); min-height: var(--size); height: var(--size); }
  .floating { background: var(--surface); box-shadow: var(--shadow), inset 0 0 0 1px var(--floating-edge); }
  button[aria-pressed='true'].floating { background: var(--selected); color: var(--on-selected); }
  button:disabled { opacity: 0.45; cursor: default; }
  .done:disabled { opacity: 1; background: none; }
  .floating:disabled { opacity: 1; color: color-mix(in srgb, var(--ink) 38%, var(--surface)); }
  @media (hover: hover) {
    button:not(:disabled):hover { background: var(--fill-pressed); }
    .main:not(:disabled):hover { background: var(--action-pressed); }
    button[aria-checked='true']:hover, button[aria-pressed='true'].floating:hover { background: var(--selected); }
  }
</style>
