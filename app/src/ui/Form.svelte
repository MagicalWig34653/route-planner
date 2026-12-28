<script lang="ts">
  // Fields with one main button. Shows what went wrong and blocks the button while it works.
  import type { Snippet } from 'svelte';
  import type { Task } from '../account/task.svelte';
  import Button from './Button.svelte';
  import type { IconName } from './Icon.svelte';
  import Note from './Note.svelte';

  interface Props { task: Task; submit: () => Promise<unknown>; action: string; icon?: IconName; /** main, unless the page has a more likely action. */ look?: 'main' | 'quiet'; children?: Snippet; after?: Snippet }
  let { task, submit, action, icon, look = 'main', children, after }: Props = $props();
</script>

<form novalidate onsubmit={(event) => { event.preventDefault(); task.run(submit); }}>
  {#if task.message}<Note alert>{task.message}</Note>{/if}
  {@render children?.()}
  <Button {look} type="submit" {icon} disabled={task.busy} aria-busy={task.busy}>{action}</Button>
  {@render after?.()}
</form>

<style>
  form { display: grid; gap: 0.95rem; }
</style>
