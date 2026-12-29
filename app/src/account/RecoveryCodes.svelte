<script lang="ts">
  // Shown once: the service itself does not know them any more.
  import Button from '../ui/Button.svelte';
  import Note from '../ui/Note.svelte';

  let { codes, onkept }: { codes: string[]; onkept: () => void } = $props();
  let copied = $state(false);

  const text = () => `Ersatzcodes für den Routenplaner (${window.location.host})\nJeder gilt einmal.\n\n${codes.join('\n')}\n`;

  async function copy() {
    await navigator.clipboard.writeText(text());
    copied = true;
  }

  function download() {
    const link = document.createElement('a');
    link.href = URL.createObjectURL(new Blob([text()], { type: 'text/plain' }));
    link.download = 'ersatzcodes-routenplaner.txt';
    link.click();
    URL.revokeObjectURL(link.href);
  }
</script>

<p>Damit kommst du hinein, wenn dein Gerät weg ist. Jeder Code gilt einmal. Bewahre sie dort auf, wo nur du sie findest.</p>
<ol aria-label="Ersatzcodes">
  {#each codes as code (code)}<li>{code}</li>{/each}
</ol>
<div class="actions">
  <Button icon={copied ? 'check' : 'copy'} onclick={copy}>{copied ? 'Kopiert' : 'Kopieren'}</Button>
  <Button icon="download" onclick={download}>Als Datei</Button>
</div>
<Note icon="lock">Du siehst sie nur jetzt. Neue kannst du später unter „Konto“ erstellen.</Note>
<Button look="main" onclick={onkept}>Ich habe sie gesichert</Button>

<style>
  ol { display: grid; grid-template-columns: repeat(auto-fit, minmax(min(11rem, 100%), 1fr)); gap: 0.4rem 1rem; padding: 0.9rem 1rem; background: var(--fill); border-radius: var(--radius); font: 700 min(1rem, 5.5vw) ui-monospace, Menlo, monospace; line-height: 1.35; }
  .actions { display: grid; grid-template-columns: repeat(auto-fit, minmax(min(8rem, 100%), 1fr)); gap: 0.6rem; }
</style>
