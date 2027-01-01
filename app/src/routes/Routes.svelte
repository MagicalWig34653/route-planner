<script lang="ts">
  import { MediaQuery } from 'svelte/reactivity';
  import { api } from '../account/api';
  import { count } from '../account/format';
  import { Task } from '../account/task.svelte';
  import { length, metres } from '../planner/words';
  import { saveSettings, settings } from '../settings.svelte';
  import Button from '../ui/Button.svelte';
  import Field from '../ui/Field.svelte';
  import Form from '../ui/Form.svelte';
  import Icon from '../ui/Icon.svelte';
  import Loaded from '../ui/Loaded.svelte';
  import Note from '../ui/Note.svelte';
  import Page from '../ui/Page.svelte';
  import Sheet from '../ui/Sheet.svelte';
  import { follow, navigate } from '../ui/views.svelte';
  import FolderField from './FolderField.svelte';
  import Row from '../ui/Row.svelte';
  import type { RideList } from '../rides/api';
  import { when } from '../rides/words';
  import type { ListedTour, Tours } from '../groups/api';
  import Propose from '../groups/Propose.svelte';
  import Folders from './Folders.svelte';
  import RoutePicture from './RoutePicture.svelte';
  import { handOver, loadShelf, openRoute, renameRoute, type Route, type Shelf } from './kept.svelte';

  const TITLES = { folders: 'Ordner', newFolder: 'Neuer Ordner', folder: 'Ordner ändern', removeFolder: 'Ordner löschen', file: 'In Ordner legen', name: 'Umbenennen', remove: 'Löschen' };
  const wide = new MediaQuery('min-width: 900px');
  const page = new Task(), task = new Task();
  let folder = $state<number | null>(null), wanted = $state(''), selecting = $state(false);
  let selected = $state<number[]>([]);
  let sheet = $state<keyof typeof TITLES>('folders'), open = $state(false);
  let name = $state(''), target = $state<number | null>(null);
  /** Whose routes are shown: everything, the own ones, or those of one group. */
  let owner = $state<'all' | 'own' | number>('all');
  let proposing = $state(false);

  /** Without network there are no groups to show. */
  const loadTours = () => api<Tours>('GET', '/api/tours').catch((): Tours => ({ groups: [], tours: [] }));
  let groups = $state.raw<Tours>({ groups: [], tours: [] });
  const reloadTours = async () => void (groups = await loadTours());
  void reloadTours();

  /** Without network the list of rides is just not there. */
  const rides = api<RideList>('GET', '/api/rides').catch((): RideList => ({ rides: [] }));
  const together = (route: Route) => route.shared_by ? `von ${route.shared_by}` : route.shared_with.length ? `mit ${route.shared_with.join(', ')}` : '';

  const shown = ({ routes }: Shelf) => {
    const words = wanted.trim().toLocaleLowerCase('de');
    if (typeof owner === 'number') return [];
    return routes.filter((route) => (folder === null || route.folder_id === folder) && [route.name, ...route.places].some((text) => text.toLocaleLowerCase('de').includes(words)));
  };
  /** Folders hold only own routes; while routes are being chosen, only those can be. */
  const shownTours = (): ListedTour[] => {
    const words = wanted.trim().toLocaleLowerCase('de');
    if (owner === 'own' || folder !== null || selecting) return [];
    return groups.tours.filter((tour) => (owner === 'all' || tour.group_id === owner) && [tour.name, tour.meeting_point].some((text) => text.toLocaleLowerCase('de').includes(words)));
  };
  function belongsTo(next: typeof owner) {
    owner = next;
    folder = null;
    selected = [];
  }
  const STATES = { proposed: 'Wartet auf Freigabe', returned: 'Zurückgegeben', approved: '' };

  function show(what: keyof typeof TITLES, start = '') {
    name = start;
    target = null;
    task.clear();
    sheet = what;
    open = true;
  }
  function choose(id: number | null) {
    folder = id;
    if (id !== null) owner = 'all';
    selected = [];
    if (sheet === 'folders') open = false;
  }
  const toggle = (id: number) => (selected = selected.includes(id) ? selected.filter((other) => other !== id) : [...selected, id]);
  const stop = () => {
    selected = [];
    selecting = false;
  };
  const pick = (route: Route) => (selecting ? toggle(route.id) : page.run(async () => {
    await openRoute(route.id);
    navigate('/');
  }));
  function startNew() {
    handOver.open = 'nothing';
    navigate('/');
  }
  async function finish(reload: () => Promise<void>) {
    await reload();
    stop();
    open = false;
  }
</script>

<Page title="Routen" need="account" wide tabs>
  {#snippet corner()}<Button look="plain" icon="group" onclick={() => navigate('/groups')}>Gruppen</Button><Button look="plain" icon="person" onclick={() => navigate('/account')}>Konto</Button>{/snippet}
  {#snippet actions()}<Button look="main" icon="plus" onclick={startNew}>Neue Route</Button>{/snippet}
  <Loaded load={loadShelf}>
    {#snippet children(shelf, reload)}
      {const current = $derived(shelf.folders.find(({ id }) => id === folder))}
      {const routes = $derived(shown(shelf))}
      {const chosen = $derived(shelf.routes.filter(({ id }) => selected.includes(id)))}
      {const tours = $derived(shownTours())}
      {const ofGroup = $derived(groups.groups.find(({ id }) => id === owner))}
      {const title = $derived(ofGroup?.name ?? (owner === 'own' ? 'Persönlich' : (current?.name ?? 'Alle Routen')))}
      {#if shelf.offline}<Note icon="warning" title="Ohne Netz">Hier sind die Routen, die auf diesem Gerät liegen.</Note>{/if}
      {#await rides then { rides }}
        {#if rides.length}
          <section aria-label="Deine Ausfahrten">
            <h2>Ausfahrten</h2>
            <ul>{#each rides as ride (ride.id)}<Row icon="person" title={ride.name} text="{when(ride.starts_at)}, {count(ride.people, 'Person', 'Personen')}" href="/ride#id={ride.id}" />{/each}</ul>
          </section>
        {/if}
      {/await}
      <div class={{ shelf: wide.current }}>
        {#snippet belonging()}
          <div class="belongs" role="group" aria-label="Gehört zu">
            <Button aria-pressed={owner === 'all'} onclick={() => belongsTo('all')}>Alles</Button>
            <Button aria-pressed={owner === 'own'} onclick={() => belongsTo('own')}>Persönlich</Button>
            {#each groups.groups as each (each.id)}<Button icon="group" aria-pressed={owner === each.id} onclick={() => belongsTo(each.id)}>{each.name}</Button>{/each}
          </div>
        {/snippet}
        {#if wide.current}<nav aria-label="Ordner">
          {#if groups.groups.length}<h2>Gehört zu</h2>{@render belonging()}<h2>Ordner</h2>{/if}
          <Folders {shelf} tours={owner === 'own' ? 0 : groups.tours.length} chosen={folder} onchoose={choose} oncreate={() => show('newFolder')} />
        </nav>{/if}
        <section aria-label={title}>
          {#if !wide.current && groups.groups.length}{@render belonging()}{/if}
          {#if shelf.routes.length === 0 && shelf.folders.length === 0 && !groups.tours.length}
            <Note icon="bookmark" title="Noch keine Route gesichert">Plane eine Strecke auf der Karte und tippe dort auf „Sichern“. Danach findest du sie hier, auf jedem Gerät.</Note>
          {:else}
            <label class="search"><Icon name="search" /><input type="search" placeholder="Route oder Ort" aria-label="Route oder Ort suchen" bind:value={wanted} /></label>
            <div class="bar">
              {#if !wide.current}<Button icon="folder" onclick={() => show('folders')}>{current?.name ?? 'Alle Routen'}</Button>{:else}<h2>{title}</h2>{/if}
              {#if current}<Button icon="pencil" label="Ordner ändern" onclick={() => show('folder', current.name)} />{/if}
              <span></span>
              <Button aria-pressed={selecting} onclick={() => (selecting ? stop() : (selecting = true))}>{selecting ? 'Fertig' : 'Auswählen'}</Button>
              <Button icon={settings.routesAsList ? 'grid' : 'list'} label={settings.routesAsList ? 'Als Kacheln zeigen' : 'Als Liste zeigen'} onclick={() => saveSettings({ routesAsList: !settings.routesAsList })} />
            </div>
            {#if page.message}<Note alert>{page.message}</Note>{/if}
            {#if routes.length || tours.length}
              <ul class={['routes', settings.routesAsList ? 'list' : 'tiles']} aria-busy={page.busy}>
                {#each routes as route (route.id)}
                  <li class={{ picked: selected.includes(route.id) }}>
                    <button type="button" disabled={page.busy} aria-pressed={selecting ? selected.includes(route.id) : undefined} onclick={() => pick(route)}>
                      <span class="picture"><RoutePicture {route} />{#if selecting}<i>{#if selected.includes(route.id)}<Icon name="check" />{/if}</i>{/if}</span>
                      <span class="text"><b>{route.name}</b><small class="soft">{length(route.length_m)}{route.climb_m === null ? '' : `, ${metres(route.climb_m)} bergauf`}</small>{#if groups.groups.length}<small class="soft">Persönlich</small>{/if}{#if together(route)}<small class="soft">{together(route)}</small>{/if}{#if shelf.kept.includes(route.id)}<small class="soft">Auch ohne Netz</small>{/if}</span>
                    </button>
                  </li>
                {/each}
                {#each tours as tour (tour.id)}
                  <li>
                    <a href="/group#tour={tour.id}" onclick={(event) => follow(event, `/group#tour=${tour.id}`)}>
                      <span class="picture"><RoutePicture route={tour} /></span>
                      <span class="text"><b>{tour.name}</b><small class="soft">{length(tour.length_m)}{tour.climb_m === null ? '' : `, ${metres(tour.climb_m)} bergauf`}</small><small class="group"><Icon name="group" />{tour.group}</small>{#if tour.state !== 'approved'}<small class="state">{STATES[tour.state]}</small>{/if}</span>
                    </a>
                  </li>
                {/each}
              </ul>
              <p class="soft">Karte: © OpenStreetMap-Mitwirkende, Gelände: Mapterhorn</p>
            {:else if wanted.trim()}
              <Note icon="search" title="Nichts gefunden">Keine Route heißt so oder führt durch diesen Ort.</Note>
            {:else if ofGroup}
              <Note icon="group" title="Noch keine Tour">Wähle eine eigene Route aus und schlage sie der Gruppe vor.</Note>
            {:else}
              <Note icon="folder" title="Hier liegt noch nichts">Wähle unter „Alle Routen“ Routen aus und lege sie in diesen Ordner.</Note>
            {/if}
          {/if}
        </section>
      </div>

      {#if selecting}
        <div class="chosen" role="group" aria-label="Ausgewählte Routen">
          <b role="status">{count(chosen.length, 'Route', 'Routen')} ausgewählt</b>
          <Button icon="folder" disabled={!chosen.length} onclick={() => { show('file'); target = shelf.folders.find(({ id }) => id !== folder)?.id ?? null; }}>In Ordner legen</Button>
          {#if chosen.length === 1 && groups.groups.length && !chosen[0].shared_by}<Button icon="group" onclick={() => (proposing = true)}>Einer Gruppe vorschlagen</Button>{/if}
          {#if chosen.length === 1}<Button icon="pencil" onclick={() => show('name', chosen[0].name)}>Umbenennen</Button>{/if}
          <Button icon="trash" disabled={!chosen.length} onclick={() => show('remove')}>Löschen</Button>
        </div>
      {/if}

      <Propose chosenRoute={selected[0]} bind:open={proposing} done={async () => { await reloadTours(); stop(); }} />

      <Sheet title={TITLES[sheet]} bind:open>
        {#if sheet === 'folders'}
          <Folders {shelf} tours={owner === 'own' ? 0 : groups.tours.length} chosen={folder} onchoose={choose} oncreate={() => show('newFolder')} />
        {:else if sheet === 'newFolder'}
          <Form {task} action="Anlegen" submit={async () => {
            const { id } = await api<{ id: number }>('POST', '/api/folders', { name });
            // Made for the routes that are chosen right now.
            if (selected.length) await api('PATCH', '/api/routes', { ids: selected, folder_id: id });
            await finish(reload);
            folder = id;
          }}>
            <Field label="Name" hint="Zum Beispiel „Nach der Arbeit“" maxlength={60} bind:value={name} error={task.field('name')} />
          </Form>
        {:else if sheet === 'folder' && current}
          <Form {task} action="Sichern" submit={async () => { await api('PATCH', `/api/folders/${current.id}`, { name }); await finish(reload); }}>
            <Field label="Name" maxlength={60} bind:value={name} error={task.field('name')} />
            {#snippet after()}<Button icon="trash" disabled={task.busy} onclick={() => show('removeFolder')}>Ordner löschen</Button>{/snippet}
          </Form>
        {:else if sheet === 'removeFolder' && current}
          <p>Der Ordner „{current.name}“ verschwindet. Die Routen darin bleiben unter „Alle Routen“.</p>
          <Form {task} danger action="Ordner löschen" submit={async () => { await api('DELETE', `/api/folders/${current.id}`); await finish(reload); folder = null; }} />
        {:else if sheet === 'file'}
          {#if shelf.folders.length}
            <Form {task} action="Hineinlegen" submit={async () => { await api('PATCH', '/api/routes', { ids: selected, folder_id: target }); await finish(reload); }}>
              <FolderField folders={shelf.folders} required bind:value={target} />
              {#snippet after()}
                <Button icon="plus" disabled={task.busy} onclick={() => show('newFolder')}>Neuer Ordner</Button>
                {#if chosen.some((route) => route.folder_id !== null)}<Button disabled={task.busy} onclick={() => task.run(async () => { await api('PATCH', '/api/routes', { ids: selected, folder_id: null }); await finish(reload); })}>Aus dem Ordner nehmen</Button>{/if}
              {/snippet}
            </Form>
          {:else}
            <p>Du hast noch keinen Ordner.</p>
            <Button look="main" icon="plus" onclick={() => show('newFolder')}>Neuer Ordner</Button>
          {/if}
        {:else if sheet === 'name'}
          <Form {task} action="Sichern" submit={async () => { await renameRoute(selected[0], name); await finish(reload); }}>
            <Field label="Name" maxlength={100} bind:value={name} error={task.field('name')} />
          </Form>
        {:else if sheet === 'remove'}
          <p>{chosen.length === 1 ? `„${chosen[0].name}“ wird` : `${count(chosen.length, 'Route', 'Routen')} werden`} auf allen deinen Geräten gelöscht. Das lässt sich nicht rückgängig machen.</p>
          <Form {task} danger action="Endgültig löschen" submit={async () => { await api('DELETE', '/api/routes', { ids: selected }); await finish(reload); }} />
        {/if}
      </Sheet>
    {/snippet}
  </Loaded>
</Page>

<style>
  .shelf { display: grid; grid-template-columns: 15rem 1fr; gap: 2rem; align-items: start; }
  nav { display: grid; gap: 0.4rem; justify-items: start; position: sticky; top: 1rem; }
  nav > :global(ul) { width: 100%; }
  section { display: grid; gap: 0.9rem; }
  h2 { font-size: 1.15rem; }
  .search { display: flex; align-items: center; gap: 0.6rem; min-height: 3rem; padding: 0 1rem; border-radius: var(--radius-pill); background: var(--fill); }
  .search:focus-within { outline: 3px solid var(--focus); outline-offset: 2px; }
  .search input { flex: 1; min-height: 3rem; border: 0; background: none; outline: none; }
  .search input::placeholder { color: var(--ink-soft); opacity: 1; }
  .bar { display: flex; flex-wrap: wrap; align-items: center; gap: 0.5rem; }
  .bar > :global(button) { flex: none; max-width: 100%; }
  .bar span { flex: 1; }
  .routes button, .routes a { width: 100%; border: 0; padding: 0; background: none; text-align: left; cursor: pointer; border-radius: 0.8rem; }
  .routes a { display: block; color: inherit; text-decoration: none; }
  .belongs { display: flex; flex-wrap: wrap; gap: 0.5rem; }
  /* On a phone one row that scrolls, however many groups there are. The padding keeps the focus ring whole. */
  @media (max-width: 759px) {
    .belongs { flex-wrap: nowrap; overflow-x: auto; min-width: 0; padding: 5px; margin: -5px; scrollbar-width: none; }
    .belongs > :global(button) { flex: none; white-space: nowrap; }
  }
  .belongs > :global(button[aria-pressed='true']), .belongs > :global(button[aria-pressed='true']:hover) { background: var(--selected); color: var(--on-selected); }
  .group { display: flex; align-items: center; gap: 0.3rem; }
  .state { font-weight: 700; }
  .picture { position: relative; display: block; }
  .picture i { position: absolute; top: 0.5rem; left: 0.5rem; width: 1.7rem; height: 1.7rem; display: grid; place-items: center; border: 2px solid var(--ink); border-radius: 0.5rem; background: var(--surface); }
  .picked i { background: var(--selected); color: var(--on-selected); }
  .text { display: block; overflow-wrap: anywhere; }
  small { display: block; }
  .tiles { display: grid; grid-template-columns: repeat(auto-fill, minmax(min(9.5rem, 100%), 1fr)); gap: 1rem 0.9rem; }
  .tiles .text { padding-top: 0.45rem; }
  .list li { padding: 0.5rem 0; border-bottom: 1px solid var(--line); }
  .list button, .list a { display: flex; flex-wrap: wrap; align-items: center; gap: 0.4rem 0.9rem; }
  .list .text { flex: 1 1 8rem; }
  .list .picture { flex: 0 0 6.5rem; }
  .chosen { position: sticky; bottom: calc(0.8rem + var(--docked, 0rem) + env(safe-area-inset-bottom)); justify-self: center; display: flex; flex-wrap: wrap; align-items: center; justify-content: center; gap: 0.5rem; padding: 0.7rem 0.9rem; border-radius: var(--radius-pill); background: var(--selected); color: var(--on-selected); box-shadow: var(--shadow); }
  .chosen b { padding: 0 0.4rem; }
  @media (max-width: 480px) { .chosen b { flex: 1 0 100%; text-align: center; } .chosen > :global(button) { padding: 0.35rem 0.75rem; } }
  @media (min-width: 900px) { .tiles { grid-template-columns: repeat(auto-fill, minmax(13rem, 1fr)); } }
</style>
