<script lang="ts">
  // A panel for one task: rises from the bottom on phones, sits in the middle on wide screens.
  import { setContext, type Snippet } from 'svelte';
  import Button from './Button.svelte';

  let { title, open = $bindable(false), children }: { title: string; open?: boolean; children: Snippet } = $props();
  let dialog: HTMLDialogElement, heading: HTMLElement | undefined = $state();
  const id = $props.id();
  setContext('close-sheet', () => dialog.close());
  /** Something was typed or chosen: then a tap beside the panel does not throw it away. */
  let dirty = false;

  $effect(() => {
    if (open && !dialog.open) { dirty = false; dialog.showModal(); heading?.focus(); }
    if (!open && dialog.open) dialog.close();
  });
</script>

<!-- A click next to an untouched panel closes it; keyboard users have Escape and the close button.
     The close event comes a little late; by then the panel can be open again. -->
<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_noninteractive_element_interactions -->
<dialog bind:this={dialog} aria-labelledby={id} onclose={(event) => { if (!event.currentTarget.open) open = false; }} oninput={() => (dirty = true)} onclick={(event) => event.target === dialog && !dirty && dialog.close()}>
  {#if open}
    <div class="panel">
      <header>
        <h2 {id} bind:this={heading} tabindex="-1">{title}</h2>
        <Button look="quiet" icon="close" label="Schließen" onclick={() => dialog.close()} />
      </header>
      {@render children()}
    </div>
  {/if}
</dialog>

<style>
  dialog { border: 0; padding: 0; margin: auto auto 0; width: 100%; max-width: 32rem; max-height: calc(100dvh - 3rem); color: inherit; background: var(--surface); border-radius: var(--radius-pill) var(--radius-pill) 0 0; box-shadow: var(--shadow-sheet); overflow: auto; overscroll-behavior: contain; }
  dialog[open] { animation: rise 0.22s ease-out; }
  dialog::backdrop { background: #03161b59; }
  .panel { padding: 1rem 1.1rem calc(1.2rem + env(safe-area-inset-bottom)); display: grid; gap: 0.9rem; }
  h2 { outline: none; font-size: min(1.4rem, 30px); hyphens: auto; }
  header { display: flex; align-items: center; justify-content: space-between; gap: 1rem; }
  @keyframes rise { from { transform: translateY(2.5rem); opacity: 0; } }
  @media (min-width: 700px) {
    dialog { margin: auto; border-radius: var(--radius-pill); }
  }
</style>
