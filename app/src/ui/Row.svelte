<script lang="ts">
  // One line of a list: what it is and a line below. Leads somewhere (href), opens something (onclick), or has its own actions.
  import type { Snippet } from 'svelte';
  import Icon, { type IconName } from './Icon.svelte';
  import { follow } from './views.svelte';

  interface Props { icon?: IconName; /** instead of the icon */ picture?: Snippet; title: string; text?: string; href?: string; onclick?: () => void; label?: string; children?: Snippet }
  let { icon, picture, title, text, href, onclick, label, children }: Props = $props();
</script>

{#snippet content()}
  {#if picture}<span class="thumb">{@render picture()}</span>{:else if icon}<Icon name={icon} />{/if}
  <span class="text"><b>{title}</b>{#if text}<small class="soft">{text}</small>{/if}</span>
{/snippet}

<li>
  {#if href}
    <a {href} onclick={(event) => follow(event, href)}>{@render content()}<Icon name="chevron" /></a>
  {:else if onclick}
    <button type="button" aria-label={label} {onclick}>{@render content()}<Icon name="chevron" /></button>
  {:else}
    {@render content()}
  {/if}
  {@render children?.()}
</li>

<style>
  li, a, button { display: flex; align-items: center; gap: 0.8rem; min-height: 3.2rem; }
  li { flex-wrap: wrap; padding: 0.35rem 0; }
  li:not(:last-child) { border-bottom: 1px solid var(--line); }
  a, button { flex: 1; text-decoration: none; text-align: left; padding: 0; border: 0; background: none; cursor: pointer; }
  .text { flex: 1 1 9rem; overflow-wrap: anywhere; }
  small { display: block; }
  li > :global(svg), a > :global(svg), button > :global(svg) { flex: none; }
  .thumb { flex: none; width: 4.5rem; }
</style>
