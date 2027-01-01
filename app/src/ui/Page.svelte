<script lang="ts">
  // A page over the map. The map stays as it is underneath.
  import { onMount, type Snippet } from 'svelte';
  import { askToSignIn, loadSession, session } from '../account/session.svelte';
  import { feedback } from '../feedback/feedback.svelte';
  import Button from './Button.svelte';
  import Loaded from './Loaded.svelte';
  import Note from './Note.svelte';
  import LegalLinks from '../legal/LegalLinks.svelte';
  import Tabs from './Tabs.svelte';
  import { location, navigate, viewFor } from './views.svelte';

  /** back: where the button at the top leads; need: who may see the page; corner: opposite the button; actions: beside the title; tabs: one of the main pages, which are reached from each other instead of a way back. */
  interface Props { title: string; intro?: string; back?: { path: string; text: string }; need?: 'account' | 'admin'; wide?: boolean; tabs?: boolean; corner?: Snippet; actions?: Snippet; children: Snippet }
  /** Back to what this page lies on, otherwise to the map. Fixed when it opens: another page may come to lie on this one. */
  const under = { path: location.over ? location.path + location.search + location.hash : '/', text: (location.over && viewFor(location.path)?.title) || 'Karte' };
  let { title, intro, back = under, need, wide = false, tabs = false, corner, actions, children }: Props = $props();
  let heading: HTMLHeadingElement;
  const before = location.over ? document.title : 'Routenplaner';

  // Screen readers and keyboard start where the page, or its next step, starts.
  $effect(() => {
    document.title = `${title} · Routenplaner`;
    heading.focus({ preventScroll: true });
  });
  onMount(() => () => (document.title = before));
</script>

<div class="page">
  <div class={['inner', { notice: session.me?.moved_to, wide, tabs }]}>
    <nav aria-label="Seite">
      {#if tabs}<Tabs docked={!session.me?.moved_to} />{:else}<Button look="plain" icon="back" onclick={() => navigate(back.path)}>{back.text}</Button>{/if}
      {#if session.me}<div class="right">{@render corner?.()}{#if feedback.ready}<Button look="plain" icon="chat" label="Rückmeldung geben" onclick={() => (feedback.open = true)} />{/if}</div>{/if}
    </nav>
    <header>
      <div><h1 bind:this={heading} tabindex="-1">{title}</h1>{#if session.me}{@render actions?.()}{/if}</div>
      {#if intro}<p class="soft">{intro}</p>{/if}
    </header>
    {#if !need || session.me}
      {#if need === 'admin' && !session.me?.user.is_admin}
        <Note icon="lock" title="Diese Seite sehen nur Admins">Wer den Server betreibt, kann dich unter „Konten“ dazu machen.</Note>
      {:else}
        {@render children()}
      {/if}
    {:else if session.me === null}
      <p>Dafür brauchst du ein Konto auf diesem Server.</p>
      <Button look="main" onclick={askToSignIn}>Anmelden</Button>
    {:else}
      <Loaded load={loadSession}>{#snippet children()}{/snippet}</Loaded>
    {/if}
    <LegalLinks />
  </div>
</div>

<style>
  .page { position: fixed; inset: 0; z-index: 10; overflow: auto; overscroll-behavior: contain; background: var(--surface); }
  .inner { max-width: 34rem; margin: 0 auto; padding: calc(0.6rem + env(safe-area-inset-top)) 1.1rem calc(2.5rem + env(safe-area-inset-bottom)); display: grid; gap: 1.1rem; }
  /* Room for the notice about the new address (Moved.svelte). */
  .notice { padding-bottom: 14rem; }
  .wide { max-width: 78rem; }
  @media (min-width: 760px) { .wide > :global(button) { justify-self: start; } }
  /* Room for the tabs at the bottom of a phone. */
  .tabs { --docked: 4.2rem; }
  .tabs:not(.notice) { padding-bottom: calc(6.5rem + env(safe-area-inset-bottom)); }
  @media (min-width: 760px) { .tabs { --docked: 0rem; } .tabs:not(.notice) { padding-bottom: 2.5rem; } }
  nav { margin: 0 -1rem; display: flex; flex-wrap: wrap; justify-content: space-between; }
  .right { display: flex; margin-left: auto; }
  header > div { display: flex; flex-wrap: wrap; align-items: center; justify-content: space-between; gap: 0.6rem; }
  header { display: grid; gap: 0.35rem; }
  h1 { font-size: 1.7rem; outline: none; overflow-wrap: anywhere; }
</style>
