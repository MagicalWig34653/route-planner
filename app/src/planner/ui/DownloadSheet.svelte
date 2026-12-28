<script lang="ts">
  import Button from '../../ui/Button.svelte';
  import Sheet from '../../ui/Sheet.svelte';
  import Switch from '../../ui/Switch.svelte';
  import type { Planner } from '../planner.svelte';

  let { planner, open = $bindable(false) }: { planner: Planner; open?: boolean } = $props();
  let hideEnds = $state(false), busy = $state(false), copied = $state(false);
  let link = $state.raw<{ url: string; until: string } | null>(null), problem = $state<string | null>(null);
  const id = $props.id();
  /** The service takes no more. */
  const MAX_LINK_BYTES = 5 * 1024 * 1024;
  const { plan } = $derived(planner);
  /** Below this, nothing much would be left between the hidden ends. */
  const mayHide = $derived(planner.route.length > 2000);
  const suggestion = $derived.by(() => {
    const names = plan.points.map(({ at }) => planner.nameOf(at)).filter((name) => name !== undefined);
    const last = names.findLast((name) => name !== names[0]);
    return plan.closed || !last ? `Runde ${names[0] ?? ''}`.trim() : `${names[0]} – ${last}`;
  });

  // A link belongs to exactly what was shared. After any change there has to be a new one.
  $effect(() => {
    void [plan, hideEnds];
    link = null;
    copied = false;
    problem = null;
  });

  function gpx() {
    if (!plan.name.trim()) planner.rename(suggestion);
    return new Blob([planner.export({ hideEnds: hideEnds && mayHide })], { type: 'application/gpx+xml' });
  }

  function download() {
    const url = URL.createObjectURL(gpx()), a = document.createElement('a');
    a.href = url;
    a.download = `${planner.plan.name.replace(/[\\/:*?"<>|\p{Cc}]+/gu, ' ').trim() || 'Route'}.gpx`;
    a.click();
    setTimeout(() => URL.revokeObjectURL(url), 60_000);
  }

  async function share() {
    const body = gpx(), { plan } = planner, hidden = hideEnds;
    if (body.size > MAX_LINK_BYTES) {
      problem = 'Die Strecke ist zu groß für einen Link. Lade stattdessen die Datei.';
      return;
    }
    busy = true;
    try {
      const response = await fetch('/api/shared-links', { method: 'POST', headers: { 'content-type': 'application/gpx+xml' }, body });
      const answer = await response.json();
      // Somebody changed the route or the switch meanwhile: this link would show something else.
      if (planner.plan !== plan || hideEnds !== hidden) link = null;
      else if (response.ok) link = { url: answer.url, until: new Date(answer.expires_at).toLocaleDateString('de-DE', { day: 'numeric', month: 'long' }) };
      else problem = answer.error;
    } catch {
      problem = 'Der Link ließ sich nicht anlegen. Prüfe deine Internetverbindung.';
    }
    busy = false;
  }

  async function copy() {
    try {
      await navigator.clipboard.writeText(link!.url);
      copied = true;
    } catch {
      problem = 'Kopieren ist hier nicht erlaubt. Markiere den Link und kopiere ihn selbst.';
    }
  }
</script>

<Sheet title="Herunterladen" bind:open>
  <div>
    <label for={id}>Name</label>
    <input {id} type="text" maxlength="100" placeholder={suggestion} value={plan.name} onchange={(event) => planner.rename(event.currentTarget.value.trim())} />
  </div>
  {#if mayHide}
    <Switch label="Start und Ziel weglassen" hint="Schneidet an beiden Enden 500 m ab, damit niemand sieht, wo du wohnst" checked={hideEnds} onchange={(hide) => (hideEnds = hide)} />
  {/if}
  <Button look="main" icon="download" onclick={download}>Datei laden (GPX)</Button>
  {#if link}
    <div class="link" role="status">
      <h3>Link für den Radcomputer</h3>
      <input type="text" readonly value={link.url} aria-label="Link" onfocus={(event) => event.currentTarget.select()} />
      <Button icon={copied ? 'check' : 'copy'} onclick={copy}>{copied ? 'Kopiert' : 'Link kopieren'}</Button>
      <p class="soft">Karoo: Öffne das Hammerhead-Dashboard, wähle dort den Import und füge den Link ein. Er gilt bis {link.until}.</p>
    </div>
  {:else}
    <Button icon="link" disabled={busy} onclick={share}>{busy ? 'Link wird angelegt …' : 'Link für den Radcomputer'}</Button>
  {/if}
  {#if problem}<p role="alert" class="problem">{problem}</p>{/if}
  <p class="soft">Deine Strecke bleibt in diesem Browser. Erst der Link legt sie auf den Server, dort gilt er 30 Tage.</p>
</Sheet>

<style>
  label { font-weight: 700; }
  input { width: 100%; height: 3rem; border: 0; border-radius: 0.95rem; background: var(--fill); padding: 0 0.9rem; margin-top: 0.25rem; }
  input::placeholder { color: var(--ink-soft); opacity: 1; }
  .link { display: grid; gap: 0.6rem; background: var(--fill); border-radius: var(--radius); padding: 0.9rem; }
  .link input, .link :global(button) { background: var(--surface-raised); margin: 0; }
  .problem { color: var(--accent-text); font-weight: 700; }
</style>
