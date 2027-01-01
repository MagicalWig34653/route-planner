<script lang="ts">
  // Fields with one main button. Shows what went wrong and blocks the button while it works.
  import { getContext, type Snippet } from 'svelte';
  import type { Task } from '../account/task.svelte';
  import Button from './Button.svelte';
  import type { IconName } from './Icon.svelte';
  import Note from './Note.svelte';

  interface Props { task: Task; submit: () => Promise<unknown>; action: string; icon?: IconName; /** main, unless the page has a more likely action. */ look?: 'main' | 'quiet'; /** Removes something: not highlighted, with a way out. Only inside a Sheet. */ danger?: boolean; children?: Snippet; after?: Snippet }
  let { task, submit, action, icon, look = 'main', danger = false, children, after }: Props = $props();
  const close = getContext<(() => void) | undefined>('close-sheet');
</script>

<form novalidate onsubmit={(event) => { event.preventDefault(); task.run(submit); }}>
  {#if task.message}<Note alert>{task.message}</Note>{/if}
  {@render children?.()}
  <Button look={danger ? 'danger' : look} type="submit" icon={danger ? (icon ?? 'trash') : icon} disabled={task.busy} aria-busy={task.busy}>{action}</Button>
  {#if danger}<Button disabled={task.busy} onclick={close}>Abbrechen</Button>{/if}
  {@render after?.()}
</form>

<style>
  form { display: grid; gap: 0.95rem; }
</style>
