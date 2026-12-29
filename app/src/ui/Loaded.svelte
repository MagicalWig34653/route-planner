<script lang="ts" generics="Data">
  // Shows what comes from the service: its shape while it loads, what to do when it fails, then the content.
  import { onMount, type Snippet } from 'svelte';
  import { ApiError } from '../account/api';
  import Button from './Button.svelte';
  import Note from './Note.svelte';

  /** every: milliseconds until it is loaded again on its own, or false. */
  interface Props { load: () => Promise<Data>; every?: (data: Data) => number | false; children: Snippet<[Data, () => Promise<void>]> }
  let { load, every, children }: Props = $props();
  let data = $state.raw<Data>();
  let phase = $state<'loading' | 'loaded' | 'failed'>('loading');
  let problem = $state<Error>();
  let timer: ReturnType<typeof setTimeout> | undefined;
  let gone = false;

  /** What is there stays visible while it is loaded again. */
  async function reload() {
    clearTimeout(timer);
    try {
      data = await load();
      phase = 'loaded';
    } catch (error) {
      problem = error as Error;
      phase = 'failed';
    }
    const wait = !gone && data !== undefined && every?.(data);
    if (wait) timer = setTimeout(reload, wait);
  }
  onMount(() => {
    reload();
    return () => {
      gone = true;
      clearTimeout(timer);
    };
  });
</script>

{#if phase === 'failed'}
  <Note alert>{problem?.message}</Note>
  <!-- What is gone does not come back. -->
  {#if !(problem instanceof ApiError && problem.status === 404)}<Button onclick={reload}>Erneut versuchen</Button>{/if}
{/if}
{#if data !== undefined}
  {@render children(data, reload)}
{:else if phase === 'loading'}
  <div class="shape" role="status"><span class="visually-hidden">Wird geladen …</span><i></i><i></i><i></i></div>
{/if}

<style>
  /* Pages that are there at once do not flicker. */
  .shape { display: grid; gap: 0.8rem; animation: appear 0.1s 0.2s backwards; }
  @keyframes appear { from { opacity: 0; } }
  i { height: 3.2rem; border-radius: var(--radius); background: var(--fill); animation: wait 1.2s ease-in-out infinite alternate; }
  i:first-of-type { height: 1.6rem; width: 45%; }
  @keyframes wait { to { opacity: 0.45; } }
</style>
