<script lang="ts">
  // Opens a GPX file from the device.
  import Button from '../../ui/Button.svelte';
  import type { Planner } from '../planner.svelte';

  let { planner, onopened, onproblem }: { planner: Planner; onopened: () => void; onproblem: (text: string) => void } = $props();
  let input: HTMLInputElement;
  const MAX_BYTES = 20e6;

  async function open() {
    const file = input.files?.[0];
    if (!file) return;
    try {
      if (file.size > MAX_BYTES) throw new RangeError();
      planner.open(new Uint8Array(await file.arrayBuffer()), file.name);
      onopened();
    } catch (error) {
      onproblem(error instanceof RangeError ? 'Die Datei ist zu groß. Es gehen höchstens 20 MB.' : 'In dieser Datei ist keine Strecke. Nimm eine GPX-Datei mit einem Track oder einer Route.');
    }
    // An opened route puts this button somewhere else, then the field is gone.
    if (input) input.value = '';
  }
</script>

<Button icon="file" onclick={() => input.click()}>GPX öffnen</Button>
<input bind:this={input} type="file" hidden aria-label="GPX-Datei" onchange={open} />
