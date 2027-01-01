<script lang="ts">
  import Button from '../ui/Button.svelte';
  import Segmented from '../ui/Segmented.svelte';
  import Sheet from '../ui/Sheet.svelte';
  import { saveSettings, settings } from '../settings.svelte';
  import type { MapKind } from './style';

  let { open = $bindable(false) }: { open?: boolean } = $props();
  let asking = $state(false);
  const kinds: { value: MapKind; text: string }[] = [{ value: 'bike', text: 'Radkarte' }, { value: 'plain', text: 'Karte' }, { value: 'satellite', text: 'Satellit' }];

  function choose(map: MapKind) {
    asking = map === 'satellite' && !settings.satelliteAccepted;
    if (!asking) saveSettings({ map });
  }
</script>

<Sheet title="Karte wählen" bind:open>
  <Segmented label="Kartenansicht" options={kinds} value={asking ? 'satellite' : settings.map} onchange={choose} />
  {#if asking}
    <div class="note">
      <p>Die Satellitenbilder kommen direkt von EOX in Österreich. EOX sieht dabei deine Internetadresse und den gezeigten Kartenausschnitt.</p>
      <Button onclick={() => { saveSettings({ map: 'satellite', satelliteAccepted: true }); asking = false; }}>Satellit anzeigen</Button>
    </div>
  {/if}
  {#if settings.map === 'bike' && !asking}
    <section aria-label="Legende">
      <h3>Belag</h3>
      <ul>
        <li><i class="line asphalt"></i>Asphalt</li>
        <li><i class="line rough"></i>Rau, Pflaster</li>
        <li><i class="line gravel"></i>Schotter</li>
        <li><i class="line unknown"></i>unbekannt</li>
      </ul>
      <h3>Ausgeschilderte Route</h3>
      <ul>
        <li><i class="band national"></i>Fernroute</li>
        <li><i class="band regional"></i>regional</li>
        <li><i class="band local"></i>lokal</li>
        <li><i class="lanes"></i>Radstreifen</li>
      </ul>
      <p class="soft">Das breite Band zeigt eine ausgeschilderte Route, die Linie darin den Belag. „Unbekannt“ heißt: In OpenStreetMap steht dazu nichts. Deine Strecke ist rot und trägt dieselben Muster in Weiß.</p>
    </section>
  {/if}
  <a class="licenses soft" href="/licenses.html" target="_blank">Lizenzen der Software</a>
</Sheet>

<style>
  .note { background: var(--fill); border-radius: var(--radius); padding: 0.9rem; display: grid; gap: 0.7rem; justify-items: start; }
  .note :global(button) { background: var(--surface-raised); }
  section { display: grid; gap: 0.5rem; }
  .licenses { justify-self: start; min-height: 2.75rem; display: flex; align-items: center; }
  ul { display: grid; grid-template-columns: 1fr 1fr; gap: 0.45rem 1rem; margin-bottom: 0.3rem; }
  li { display: flex; align-items: center; gap: 0.6rem; }
  i { width: 2.4rem; flex: none; }
  .line { height: 0.32rem; }
  .asphalt { background: var(--asphalt); }
  .rough { background: repeating-linear-gradient(90deg, var(--rough) 0 0.9rem, transparent 0.9rem 1.2rem); }
  .gravel { background: repeating-linear-gradient(90deg, var(--gravel) 0 0.3rem, transparent 0.3rem 0.6rem); }
  .unknown { background: radial-gradient(circle, var(--unknown) 0.15rem, transparent 0.16rem) 0 0 / 0.6rem 100%; }
  .band { height: 0.9rem; border-radius: 2px; }
  .national { background: #d6336c80; }
  .regional { background: #e8a10080; }
  .local { background: #3f9d5a80; }
  .lanes { height: 0.9rem; border-block: 0.15rem solid var(--asphalt); background: light-dark(#fbe3a4, #8a7640); }
</style>
