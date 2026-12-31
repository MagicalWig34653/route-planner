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
  import { navigate } from '../ui/views.svelte';
  import FolderField from './FolderField.svelte';
  import Row from '../ui/Row.svelte';
  import type { RideList } from '../rides/api';
  import { when } from '../rides/words';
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

  /** Without network the list of rides is just not there. */
  const rides = api<RideList>('GET', '/api/rides').catch((): RideList => ({ rides: [] }));
  const together = (route: Route) => route.shared_by ? `von ${route.shared_by}` : route.shared_with.length ? `mit ${route.shared_with.join(', ')}` : '';

  const shown = ({ routes }: Shelf) => {
    const words = wanted.trim().toLocaleLowerCase('de');
    return routes.filter((route) => (folder === null || route.folder_id === folder) && [route.name, ...route.places].some((text) => text.toLocaleLowerCase('de').includes(words)));
  };

  function show(what: keyof typeof TITLES, start = '') {
    name = start;
    target = null;
    task.clear();
    sheet = what;
    open = true;
  }
  function choose(id: number | null) {
    folder = id;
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

<Page title="Routen" need="account" wide>
  {#snippet corner()}<Button look="plain" icon="group" onclick={() => navigate('/groups')}>Gruppen</Button><Button look="plain" icon="person" onclick={() => navigate('/account')}>Konto</Button>{/snippet}
  {#snippet actions()}<Button look="main" icon="plus" onclick={startNew}>Neue Route</Button>{/snippet}
  <Loaded load={loadShelf}>
    {#snippet children(shelf, reload)}
      {const current = $derived(shelf.folders.find(({ id }) => id === folder))}
      {const routes = $derived(shown(shelf))}
      {const chosen = $derived(shelf.routes.filter(({ id }) => selected.includes(id)))}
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
        {#if wide.current}<nav aria-label="Ordner"><Folders {shelf} chosen={folder} onchoose={choose} oncreate={() => show('newFolder')} /></nav>{/if}
        <section aria-label={current?.name ?? 'Alle Routen'}>
          {#if shelf.routes.length === 0 && shelf.folders.length === 0}
            <Note icon="bookmark" title="Noch keine Route gesichert">Plane eine Strecke auf der Karte und tippe dort auf „Sichern“. Danach findest du sie hier, auf jedem Gerät.</Note>
          {:else}
            <label class="search"><Icon name="search" /><input type="search" placeholder="Route oder Ort" aria-label="Route oder Ort suchen" bind:value={wanted} /></label>
            <div class="bar">
              {#if !wide.current}<Button icon="folder" onclick={() => show('folders')}>{current?.name ?? 'Alle Routen'}</Button>{:else}<h2>{current?.name ?? 'Alle Routen'}</h2>{/if}
              {#if current}<Button icon="pencil" label="Ordner ändern" onclick={() => show('folder', current.name)} />{/if}
              <span></span>
              <Button aria-pressed={selecting} onclick={() => (selecting ? stop() : (selecting = true))}>{selecting ? 'Fertig' : 'Auswählen'}</Button>
              <Button icon={settings.routesAsList ? 'grid' : 'list'} label={settings.routesAsList ? 'Als Kacheln zeigen' : 'Als Liste zeigen'} onclick={() => saveSettings({ routesAsList: !settings.routesAsList })} />
            </div>
            {#if page.message}<Note alert>{page.message}</Note>{/if}
            {#if routes.length}
              <ul class={['routes', settings.routesAsList ? 'list' : 'tiles']} aria-busy={page.busy}>
                {#each routes as route (route.id)}
                  <li class={{ picked: selected.includes(route.id) }}>
                    <button type="button" disabled={page.busy} aria-pressed={selecting ? selected.includes(route.id) : undefined} onclick={() => pick(route)}>
                      <span class="picture"><RoutePicture {route} />{#if selecting}<i>{#if selected.includes(route.id)}<Icon name="check" />{/if}</i>{/if}</span>
                      <span class="text"><b>{route.name}</b><small class="soft">{length(route.length_m)}{route.climb_m === null ? '' : `, ${metres(route.climb_m)} bergauf`}</small>{#if together(route)}<small class="soft">{together(route)}</small>{/if}{#if shelf.kept.includes(route.id)}<small class="soft">Auch ohne Netz</small>{/if}</span>
                    </button>
                  </li>
                {/each}
              </ul>
              <p class="soft">Karte: © OpenStreetMap-Mitwirkende, Gelände: Mapterhorn</p>
            {:else if wanted.trim()}
              <Note icon="search" title="Nichts gefunden">Keine Route heißt so oder führt durch diesen Ort.</Note>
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
          {#if chosen.length === 1}<Button icon="pencil" onclick={() => show('name', chosen[0].name)}>Umbenennen</Button>{/if}
          <Button icon="trash" disabled={!chosen.length} onclick={() => show('remove')}>Löschen</Button>
        </div>
      {/if}

      <Sheet title={TITLES[sheet]} bind:open>
        {#if sheet === 'folders'}
          <Folders {shelf} chosen={folder} onchoose={choose} oncreate={() => show('newFolder')} />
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
  .routes button { width: 100%; border: 0; padding: 0; background: none; text-align: left; cursor: pointer; border-radius: 0.8rem; }
  .picture { position: relative; display: block; }
  .picture i { position: absolute; top: 0.5rem; left: 0.5rem; width: 1.7rem; height: 1.7rem; display: grid; place-items: center; border: 2px solid var(--ink); border-radius: 0.5rem; background: var(--surface); }
  .picked i { background: var(--selected); color: var(--on-selected); }
  .text { display: block; overflow-wrap: anywhere; }
  small { display: block; }
  .tiles { display: grid; grid-template-columns: repeat(auto-fill, minmax(min(9.5rem, 100%), 1fr)); gap: 1rem 0.9rem; }
  .tiles .text { padding-top: 0.45rem; }
  .list li { padding: 0.5rem 0; border-bottom: 1px solid var(--line); }
  .list button { display: flex; flex-wrap: wrap; align-items: center; gap: 0.4rem 0.9rem; }
  .list .text { flex: 1 1 8rem; }
  .list .picture { flex: 0 0 6.5rem; }
  .chosen { position: sticky; bottom: calc(0.8rem + env(safe-area-inset-bottom)); justify-self: center; display: flex; flex-wrap: wrap; align-items: center; justify-content: center; gap: 0.5rem; padding: 0.7rem 0.9rem; border-radius: var(--radius-pill); background: var(--selected); color: var(--on-selected); box-shadow: var(--shadow); }
  .chosen b { padding: 0 0.4rem; }
  @media (max-width: 480px) { .chosen b { flex: 1 0 100%; text-align: center; } .chosen > :global(button) { padding: 0.35rem 0.75rem; } }
  @media (min-width: 900px) { .tiles { grid-template-columns: repeat(auto-fill, minmax(13rem, 1fr)); } }
</style>
