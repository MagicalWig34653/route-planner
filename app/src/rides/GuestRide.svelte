<script lang="ts">
  // Behind the link of a ride, without an account. Where somebody starts is used here and nowhere else.
  import { onDestroy } from 'svelte';
  import { api, ApiError } from '../account/api';
  import { Task } from '../account/task.svelte';
  import { loadManifest, type Manifest } from '../data/manifest';
  import { keep } from '../offline/keep';
  import { getItem, putItem, removeItems } from '../offline/store';
  import { length } from '../planner/heights';
  import type { LonLat } from '../planner/types';
  import SearchBox from '../planner/ui/SearchBox.svelte';
  import { length as far, metres } from '../planner/words';
  import Button from '../ui/Button.svelte';
  import Choice from '../ui/Choice.svelte';
  import Field from '../ui/Field.svelte';
  import Form from '../ui/Form.svelte';
  import Note from '../ui/Note.svelte';
  import Segmented from '../ui/Segmented.svelte';
  import { follow } from '../ui/views.svelte';
  import { connect, stop } from '../workers/rpc';
  import type { RouterActions } from '../workers/router.worker';
  import type { Bounds, SearchActions } from '../workers/search.worker';
  import { wayOf, type Length, type RideView } from './api';
  import { nearestOnCourse, shortlist, spotsAlong, type Spot } from './meeting';
  import People from './People.svelte';
  import RideLayout from './RideLayout.svelte';
  import RideMap, { type Mark } from './RideMap.svelte';
  import { clock, company, downloadCalendar, downloadWay, leaveAt, spotAt, spotName, when } from './words';

  let { token }: { token: string } = $props();
  /** What stays on this device: the last state of the ride, the own secret, and the own way there. */
  interface Sent { secret: string; length: Length; at_m: number; start: LonLat; way?: LonLat[] }
  /** `pending`: sent to the server and not yet known to have arrived. */
  interface Kept { view: RideView; secret?: string; start?: LonLat; way?: LonLat[]; pending?: Sent; spots: { long: Spot[]; short: Spot[] } }
  interface Proposal { spot: Spot; way: LonLat[] | null; metres: number; isNearest?: boolean }

  // svelte-ignore state_referenced_locally: the page is made anew for another link
  const KEY = `ride:${token}`;
  let kept = $state.raw<Kept>();
  let problem = $state(''), gone = $state(false), offline = $state(false);
  let name = $state(''), chosenLength = $state<Length>('long');
  let start = $state.raw<{ at: LonLat; name: string }>();
  let proposals = $state.raw<Proposal[]>([]);
  let chosen = $state('0');
  let changing = $state(false);
  const task = new Task();

  const router = new Worker(new URL('../workers/router.worker.ts', import.meta.url), { type: 'module' });
  const searcher = new Worker(new URL('../workers/search.worker.ts', import.meta.url), { type: 'module' });
  const routing = connect<RouterActions>(router), search = connect<SearchActions>(searcher);
  let manifest: Promise<Manifest> | undefined;
  const opened = () => (manifest ??= loadManifest().then(async (found) => {
    await routing.open(found);
    await search.open(found);
    return found;
  }).catch((error) => { manifest = undefined; throw error; }));
  onDestroy(() => { stop(router); stop(searcher); });

  const view = $derived(kept?.view);
  const you = $derived(view?.participants.find((p) => p.is_you));
  const way = $derived(view && wayOf(view, you && !changing ? you.length : chosenLength));
  const spots = $derived(kept?.spots[you && !changing ? you.length : chosenLength] ?? []);
  const proposal = $derived(proposals[Number(chosen)]);

  const marks = $derived.by((): Mark[] => {
    if (!view) return [];
    const others = view.participants.filter((p) => !p.is_you && p.length === (you?.length ?? p.length)).map((p) => ({ at: p.at, text: `${clock(p.time)} ${p.name}` }));
    const own = you && !changing ? [{ at: you.at, text: clock(you.time), you: true }] : proposal ? [{ at: proposal.spot.at, text: 'Treffpunkt', you: true }] : [];
    const home = !you || changing ? start?.at : kept?.start;
    return [...others, ...own, ...(home ? [{ at: home, text: 'Du', you: true }] : [])];
  });

  async function placesFor(fresh: RideView, before?: Kept) {
    const unchanged = before && JSON.stringify(before.view.ride) === JSON.stringify(fresh.ride) && before.spots.long.length;
    if (unchanged) return before.spots;
    try {
      await opened();
      const spotsOf = async (course?: LonLat[]) => (course ? spotsAlong(course, await search.placesAlong(course)) : []);
      return { long: await spotsOf(fresh.ride.long.course), short: await spotsOf(fresh.ride.short?.course) };
    } catch {
      return { long: [], short: [] };
    }
  }

  function remember(next: Kept) {
    kept = next;
    const { long, short } = next.view.ride;
    // The ride opens without network too, with the map along it and along the own way there.
    if (next.secret || next.pending) void keep(KEY, $state.snapshot(next), [...long.course, ...(short?.course ?? []), ...(next.way ?? next.pending?.way ?? [])]);
  }

  /** Takes over what the server says the ride is now, and with it whether something sent earlier has arrived. */
  async function show(fresh: RideView, before?: Kept) {
    offline = false;
    const own = fresh.participants.find((p) => p.is_you), pending = before?.pending;
    const arrived = own && pending && own.at_m === pending.at_m && own.length === pending.length;
    const next: Kept = { view: fresh, spots: await placesFor(fresh, before) };
    if (own) Object.assign(next, { secret: before?.secret ?? pending?.secret }, arrived ? { start: pending.start, way: pending.way } : { start: before?.start, way: before?.way });
    else if (pending) next.pending = pending;
    if (!own && before?.secret) void removeItems((key) => key === KEY);
    remember(next);
    if (arrived) {
      changing = false;
      proposals = [];
      task.clear();
    }
  }

  async function load() {
    const before = kept ?? (await getItem<Kept>(KEY))?.data;
    try {
      await show(await api<RideView>('POST', '/api/ride/open', { token, secret: before?.secret ?? before?.pending?.secret }), before);
    } catch (error) {
      const code = error instanceof ApiError ? error.code : '';
      if (code === 'offline' && before) {
        kept = before;
        offline = true;
      } else if (code === 'not_found') {
        void removeItems((key) => key === KEY);
        kept = undefined;
        gone = true;
        problem = 'Diese Einladung gilt nicht mehr. Frag nach einem neuen Link. Hast du schon zugesagt und willst nicht mehr dabei sein? Dann bitte die Person, die eingeladen hat, dich zu entfernen.';
      } else problem = (error as Error).message;
    }
  }

  function retry() {
    problem = '';
    void load();
  }
  void load();

  function begin(at: LonLat, place = 'dein Punkt auf der Karte') {
    start = { at, name: place };
    proposals = [];
    task.clear();
  }

  /** The way there is found on this device, so that the start never leaves it. */
  async function find() {
    if (!name.trim() && !changing) throw new ApiError('Gib deinen Namen ein.', 'invalid', 400, 'name');
    if (!start) throw new ApiError('Sag zuerst, wo du startest.', 'invalid', 400, 'start');
    const from = start.at, course = way!.course, bike = way!.bike;
    await opened();
    const at = spots.length ? spots : spotsAlong(course, []);
    const nearest = nearestOnCourse(course, from);
    const candidates: Proposal[] = [...shortlist(at, from).map((spot) => ({ spot, way: null, metres: 0 })), { spot: nearest, way: null, metres: 0, isNearest: true }];
    for (const candidate of candidates) {
      const line = await routing.leg(from, candidate.spot.at, bike, true).catch(() => null);
      candidate.way = line?.coordinates.map(([lon, lat]): LonLat => [lon, lat]) ?? null;
      candidate.metres = length(line?.coordinates ?? [[...from, null], [...candidate.spot.at, null]]);
    }
    const [public_, plain] = [candidates.filter((c) => !c.isNearest), candidates.at(-1)!];
    public_.sort((a, b) => Number(!a.way) - Number(!b.way) || a.metres - b.metres);
    proposals = [...public_.slice(0, 3), plain];
    chosen = '0';
  }

  /** Noted on this device before it is sent: should the answer get lost, the same request is made again. */
  async function note(pending: Sent) {
    kept = { ...kept!, pending };
    const tiles = (await getItem(KEY))?.tiles ?? [];
    // A private window may refuse storage; the page still remembers it while it is open.
    await putItem({ key: KEY, data: $state.snapshot(kept), tiles }).catch(() => {});
  }

  async function send() {
    const { spot, way: line } = proposal;
    const length: Length = view!.ride.short ? chosenLength : 'long';
    const secret = kept!.secret ?? kept!.pending?.secret ?? Array.from(crypto.getRandomValues(new Uint8Array(32)), (byte) => byte.toString(16).padStart(2, '0')).join('');
    const isChange = changing && !!kept!.secret;
    await note({ secret, length, at_m: spot.at_m, start: start!.at, way: line ?? undefined });
    const wish = { token, length, at_m: spot.at_m, secret };
    try {
      const fresh = await api<RideView>('POST', isChange ? '/api/ride/change' : '/api/ride/join', isChange ? wish : { ...wish, name: name.trim() });
      // An answer cut off on the way tells nothing.
      if (!fresh.ride) throw new ApiError('', 'offline');
      await show(fresh, kept);
    } catch (error) {
      if (!(error instanceof ApiError) || (error.code !== 'offline' && error.status < 500)) throw error;
      // Whether it arrived only the server knows.
      await load();
      if (!kept?.pending) return;
      throw new ApiError(`Keine Verbindung zum Server. Ob deine ${isChange ? 'Änderung' : 'Zusage'} angekommen ist, ist noch offen. Tippe noch einmal, sobald du Netz hast. Du stehst nie doppelt in der Liste.`, 'offline');
    }
  }

  async function leave() {
    await api('POST', '/api/ride/leave', { token, secret: kept!.secret });
    await removeItems((key) => key === KEY);
    kept = { view: view!, spots: kept!.spots };
    start = undefined;
    await load();
  }

  function change() {
    changing = true;
    name = you!.name;
    chosenLength = you!.length;
    start = kept?.start && { at: kept.start, name: 'dein Start von vorhin' };
    proposals = [];
  }

  const bounds = (): Bounds => {
    const course = view!.ride.long.course, lons = course.map(([lon]) => lon), lats = course.map(([, lat]) => lat);
    return [Math.min(...lons), Math.min(...lats), Math.max(...lons), Math.max(...lats)];
  };
  const wayLength = $derived(kept?.way ? length(kept.way.map(([lon, lat]) => [lon, lat, null])) : null);
  const title = $derived(!view ? 'Ausfahrt' : you && !changing ? view.ride.name : `${view.ride.organizer} nimmt dich mit`);
</script>

{#snippet map()}
  <RideMap long={view!.ride.long.course} short={view!.ride.short?.course} way={you && !changing ? kept?.way : (proposal?.way ?? undefined)} {marks}
    onpick={!you || changing ? (at) => begin(at) : undefined} />
{/snippet}

<!-- What was sent without an answer is looked up as soon as there is network again. -->
<svelte:window ononline={load} />

<RideLayout {title} map={view ? map : undefined}>
  {#if problem && !view}
    <Note alert>{problem}</Note>
    {#if !gone}<Button onclick={retry}>Erneut versuchen</Button>{/if}
  {:else if !view || !way}
    <div role="status"><span class="visually-hidden">Wird geladen …</span><i class="waiting"></i><i class="waiting"></i></div>
  {:else}
    {#if offline}<Note icon="warning">Ohne Netz: Das ist der Stand, den dein Gerät zuletzt gesehen hat.{kept?.pending ? ' Deine letzte Eingabe ist noch nicht bestätigt.' : ''}</Note>{/if}
    {#if you && !changing}
      <p class="soft">{when(view.ride.starts_at)}</p>
      <section aria-label="Dein Treffpunkt">
        <p class="soft">Dein Treffpunkt</p>
        <h2>{spotName(spotAt(spots, you.at_m), you.at_m)}</h2>
        <p class="time"><strong>{clock(you.time)}</strong>
          {#if wayLength !== null}<span class="soft">{far(wayLength)} von dir<br />Losfahren um {leaveAt(you.time, wayLength)}</span>{/if}</p>
        {#each company(view.participants, you) as sentence (sentence)}<p>{sentence}</p>{/each}
      </section>
      {#if kept?.way}<Button look="main" icon="download" onclick={() => downloadWay(view.ride.name, kept!.way!)}>Weg zum Treffpunkt</Button>{/if}
      <Button icon="bookmark" onclick={() => downloadCalendar(view.ride.name, you.time, wayOf(view, you.length).minutes, spotName(spotAt(spots, you.at_m), you.at_m))}>In den Kalender</Button>
      <People people={view.participants} spots={kept!.spots.long} />
      <Note icon="lock">Du siehst nur Treffpunkte, nie die Starts der anderen. Dein genauer Start bleibt auf diesem Gerät.</Note>
      {#if !offline}
        <Button onclick={change}>Treffpunkt ändern</Button>
        <Button look="danger" disabled={task.busy} onclick={() => task.run(leave)}>Ich komme nicht mit</Button>
        {#if task.message}<Note alert>{task.message}</Note>{/if}
      {/if}
    {:else}
      <p>{when(way.starts_at)}<br /><span class="soft">{far(way.length_m)}{way.climb_m === null ? '' : `, ${metres(way.climb_m)} bergauf`}</span></p>
      {#if view.ride.short}
        <Segmented label="Länge" value={chosenLength} onchange={(value) => { chosenLength = value; proposals = []; }}
          options={[{ value: 'long', text: `Lang: ${far(view.ride.long.length_m)}` }, { value: 'short', text: `Kurz: ${far(view.ride.short.length_m)}` }]} />
        <p class="soft">Beide kommen um {clock(view.ride.long.arrives_at)} an. Lang ab {clock(view.ride.long.starts_at)}, kurz ab {clock(view.ride.short.starts_at)}.</p>
      {/if}
      {#if !changing}<Field label="Dein Name" autocomplete="given-name" maxlength={40} bind:value={name} error={task.field('name')} />{/if}
      <div class="start">
        <b>Wo startest du?</b>
        <SearchBox planner={{ search: { ...search, find: async (text, area) => { await opened(); return search.find(text, area); } } }} {bounds} onpick={({ lon, lat, name }) => begin([lon, lat], name)} />
        {#if !start}<p class="soft">Oder tippe auf die Karte.</p>{/if}
        {#if start}<p>Start: {start.name}</p>{/if}
        {#if task.field('start')}<p class="error" role="alert">{task.field('start')}</p>{/if}
      </div>
      <Note icon="lock" title="Die anderen sehen deinen Start nicht">Der genaue Punkt bleibt auf deinem Gerät. Wer den Server betreibt, könnte aus den geladenen Kartenstücken ungefähr ableiten, wo du startest.</Note>
      {#if !changing}<p class="soft">Alle mit diesem Link sehen deinen Namen, deinen Treffpunkt und deine Uhrzeit. 14 Tage nach dem Start der Ausfahrt wird alles gelöscht. <a href="/operator" onclick={(event) => follow(event, '/operator')}>Betreiber und Datenschutz</a></p>{/if}
      {#if proposals.length}
        <Choice label="Dein Treffpunkt" bind:value={chosen} options={proposals.map((p, i) => ({
          value: String(i),
          text: p.isNearest ? 'Nächster Punkt an der Strecke' : spotName(p.spot, p.spot.at_m),
          hint: `${far(p.metres)} von dir${p.way ? '' : ' Luftlinie'}${p.isNearest ? '. Verrät eher, wo du wohnst' : ''}`,
        }))} />
        {#if proposal.metres < 300}<Note icon="warning">Dieser Treffpunkt liegt fast an deinem Start. Alle sehen ihn.</Note>{/if}
        <Form {task} action={changing ? 'Treffpunkt ändern' : 'Ich fahre mit'} submit={send} />
      {:else}
        <Form {task} action="Treffpunkt finden" submit={find} />
      {/if}
      {#if changing}<Button onclick={() => { changing = false; proposals = []; }}>Abbrechen</Button>{:else}<p class="soft center">Du brauchst kein Konto.</p>{/if}
      {#if view.participants.length > 1}<People people={view.participants} spots={kept!.spots.long} />{/if}
    {/if}
  {/if}
</RideLayout>

<style>
  .waiting { height: 3rem; margin-bottom: 0.8rem; }
  h2 { font-size: 1.3rem; overflow-wrap: anywhere; }
  section { display: grid; gap: 0.3rem; }
  .time { display: flex; align-items: center; gap: 1rem; }
  .time strong { font-size: min(2.6rem, 60px); line-height: 1; }
  .start { display: grid; gap: 0.4rem; --search-fill: var(--fill); --search-shadow: none; }
  .error { color: var(--accent-text); font-weight: 700; }
  .center { text-align: center; }
</style>
