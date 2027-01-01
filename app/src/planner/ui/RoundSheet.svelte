<script lang="ts">
  // What somebody wants: in their own words, or set by hand. Searching happens on the server, so it needs an account.
  import { askToSignIn, session } from '../../account/session.svelte';
  import Button from '../../ui/Button.svelte';
  import Field from '../../ui/Field.svelte';
  import Segmented from '../../ui/Segmented.svelte';
  import Sheet from '../../ui/Sheet.svelte';
  import { STOPS, type Rounds, type StopKind } from '../rounds.svelte';
  import type { Bike, LonLat } from '../types';
  import { BIKES } from '../words';
  import Problem from './Problem.svelte';
  import Searching from './Searching.svelte';

  let { rounds, start, loose, startText, bike, avoidBigRoads, onbike, onlocate }: { rounds: Rounds; start: () => LonLat; /** Nobody chose the start: it is the middle of the map. */ loose: boolean; startText: string; bike: Bike; avoidBigRoads: boolean; onbike: (bike: Bike) => void; onlocate: () => void } = $props();
  const HOURS = ['1', '2', '3', '4'].map((value) => ({ value, text: `${value} h` }));
  let wish = $state(''), hours = $state('2'), stop = $state<StopKind | 'none'>('none');

  /** Which button was tapped: what happens is said right below it. */
  let words = $state(false);
  const spent = $derived(!!rounds.usage && rounds.usage.limit > 0 && rounds.usage.used >= rounds.usage.limit);

  function ask(event: SubmitEvent) {
    event.preventDefault();
    words = true;
    if (wish.trim() && !spent) void rounds.wish(wish, start(), bike, avoidBigRoads, loose);
  }
  function find() {
    words = false;
    void rounds.find({ start: start(), bike, avoid_big_roads: avoidBigRoads, minutes: Number(hours) * 60, stop: stop === 'none' ? null : stop, loose_start: loose });
  }
</script>

{#snippet state()}
  {#if rounds.busy}<Searching text="Runden werden gesucht. Das kann bis zu einer Minute dauern …" oncancel={() => rounds.cancel()} />{/if}
  {#if rounds.problem}<Problem text={rounds.problem} />{/if}
{/snippet}

<Sheet title="Runde finden" bind:open={() => rounds.asking, (open) => { rounds.asking = open; if (!open) rounds.cancel(); }}>
  {#if !session.me}
    <p>Dafür brauchst du ein Konto: Die Runden sucht der Server, für ein Handy wäre das zu viel Rechnerei.</p>
    <Button look="main" onclick={() => { rounds.asking = false; askToSignIn(); }}>Anmelden</Button>
  {:else}
    <div class="start">
      <p><b>Start und Ziel:</b> {startText}</p>
      <Button icon="locate" onclick={onlocate}>Mein Standort</Button>
    </div>
    <Segmented label="Rad" options={BIKES} value={bike} onchange={onbike} />
    <form onsubmit={ask}>
      <Field label="Dein Wunsch" placeholder="2 Stunden mit Kaffee" maxlength={300} enterkeyhint="search" autocomplete="off" bind:value={wish} />
      <Button look="main" icon="spark" type="submit" disabled={rounds.busy || spent || !wish.trim()}>Vorschlagen</Button>
      {#if words}{@render state()}{/if}
      {#if spent}
        <p class="soft">Kein KI-Wunsch mehr in diesem Monat. Unten geht es ohne KI weiter.</p>
      {:else if rounds.usage && rounds.usage.limit > 0}
        <p class="soft">
          Noch {Math.max(0, rounds.usage.limit - rounds.usage.used)} von {rounds.usage.limit} KI-Wünschen in diesem Monat.
          {#if rounds.usage.is_standin}Zurzeit antwortet eine Probe-KI. Sie versteht nur einfache Wünsche wie „2 Stunden mit Kaffee“.
          {:else}Dein Wunsch und die Namen der Orte im Umkreis gehen an die KI Claude von Anthropic, dein Standort nicht.{/if}
        </p>
      {/if}
    </form>
    <h3>Oder ohne KI einstellen</h3>
    <Segmented label="Fahrzeit" options={HOURS} value={hours} onchange={(value) => (hours = value)} />
    <Segmented label="Stopp" options={[{ value: 'none', text: 'Ohne Stopp' }, ...STOPS]} value={stop} onchange={(value) => (stop = value)} />
    <Button icon="loop" disabled={rounds.busy} onclick={find}>Runde finden</Button>
    {#if !words}{@render state()}{/if}
  {/if}
</Sheet>

<style>
  form { display: grid; gap: 0.6rem; }
  .start { display: flex; flex-wrap: wrap; align-items: center; justify-content: space-between; gap: 0.5rem; }
  h3 { margin-top: 0.3rem; border-top: 1px solid var(--line); padding-top: 0.9rem; }
</style>
