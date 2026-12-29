<script lang="ts">
  import { api } from '../account/api';
  import { count, size } from '../account/format';
  import { Task } from '../account/task.svelte';
  import Button from '../ui/Button.svelte';
  import Choice from '../ui/Choice.svelte';
  import Field from '../ui/Field.svelte';
  import Form from '../ui/Form.svelte';
  import Loaded from '../ui/Loaded.svelte';
  import Note from '../ui/Note.svelte';
  import Page from '../ui/Page.svelte';
  import Progress from '../ui/Progress.svelte';
  import Section from '../ui/Section.svelte';

  type Store = 'database' | 's3';
  interface Connection { endpoint: string; region: string; bucket: string; access_key: string }
  interface Storage {
    s3: Connection | null;
    map: { source: 'folder' | 's3'; version: string | null; copy: { state: 'running' | 'done' | 'failed'; files: number; total_bytes: number; done_bytes: number; error: string | null } | null };
    pictures: { store: Store; is_paused: boolean; left: number; problems: number; database: { count: number; bytes: number }; s3: { count: number; bytes: number } };
  }
  const EMPTY: Connection = { endpoint: '', region: '', bucket: '', access_key: '' };
  const PLACE: Record<Store, string> = { database: 'in der Datenbank', s3: 'im S3-Speicher' };

  const connecting = new Task(), maps = new Task(), pictures = new Task();
  let form = $state<Connection>({ ...EMPTY }), secret = $state('');
  let editing = $state(false);
  let source = $state<'folder' | 's3'>('folder'), store = $state<Store>('database');
  let first = true;

  async function load() {
    const data = await api<Storage>('GET', '/api/admin/storage');
    // What somebody is about to choose is not overwritten while the progress is loaded.
    if (first) {
      form = { ...EMPTY, ...data.s3 };
      source = data.map.source;
      store = data.pictures.store;
      first = false;
    }
    return data;
  }

  const moving = (data: Storage) => data.pictures.left > data.pictures.problems && !data.pictures.is_paused;
  const change = (task: Task, reload: () => Promise<void>, path: string, body: object) => task.run(async () => {
    await api('POST', `/api/admin/storage/${path}`, body);
    first = true;
    await reload();
  });

  async function chooseSource(value: 'folder' | 's3', data: Storage, reload: () => Promise<void>) {
    source = value;
    if (!(await change(maps, reload, 'map', { source: value }))) source = data.map.source;
  }

  async function connect(reload: () => Promise<void>) {
    await api('PUT', '/api/admin/storage/s3', { ...form, ...(secret && { secret_key: secret }) });
    secret = '';
    editing = false;
    first = true;
    await reload();
  }
</script>

<Page title="Speicher" intro="Karten und Bilder können auf dem Server liegen oder in einem S3-Speicher, etwa bei einem Anbieter oder im eigenen Netz." back={{ path: '/server', text: 'Server verwalten' }} need="admin">
  <Loaded {load} every={(data) => (moving(data) || data.map.copy?.state === 'running' ? 1500 : false)}>
    {#snippet children(data, reload)}
      <Section title="S3-Speicher">
        {#if data.s3 && !editing}
          <Note icon="check" title="Verbunden mit {data.s3.bucket}">{data.s3.endpoint}</Note>
          <Button onclick={() => (editing = true)}>Verbindung ändern</Button>
          <Button look="plain" disabled={connecting.busy} onclick={() => connecting.run(async () => { await api('DELETE', '/api/admin/storage/s3'); first = true; await reload(); })}>Verbindung trennen</Button>
          {#if connecting.message}<Note alert>{connecting.message}</Note>{/if}
        {:else}
          <Form task={connecting} submit={() => connect(reload)} action="Verbinden">
            <Field label="Adresse" type="url" placeholder="https://s3.example.org" bind:value={form.endpoint} error={connecting.field('endpoint')} />
            <Field label="Name des Speichers" hint="Heißt oft „Bucket“. Er muss schon angelegt sein." autocapitalize="off" spellcheck="false" bind:value={form.bucket} error={connecting.field('bucket')} />
            <Field label="Region" hint="Leer lassen, wenn dein Anbieter keine nennt." autocapitalize="off" spellcheck="false" bind:value={form.region} error={connecting.field('region')} />
            <Field label="Zugangskennung" autocomplete="off" autocapitalize="off" spellcheck="false" bind:value={form.access_key} error={connecting.field('access_key')} />
            <Field label="Geheimer Schlüssel" type="password" autocomplete="off" hint={data.s3 ? 'Ist gespeichert. Nur ausfüllen, wenn es einen neuen gibt.' : undefined} bind:value={secret} error={connecting.field('secret_key')} />
            {#snippet after()}{#if editing}<Button onclick={() => { editing = false; connecting.clear(); }}>Abbrechen</Button>{/if}{/snippet}
          </Form>
        {/if}
      </Section>

      <Section title="Karten" hint={data.map.version ? `Stand der Daten: ${data.map.version}` : undefined}>
        {#if !data.map.version}<Note icon="warning" title="Es fehlen Kartendaten">Ohne sie zeigt der Planer keine Karte. Die Anleitung des Servers beschreibt, wie du sie holst.</Note>{/if}
        {#if maps.message}<Note alert>{maps.message}</Note>{/if}
        {#if data.map.copy?.state === 'running'}
          <Progress label="Karten werden kopiert" value={data.map.copy.done_bytes} max={data.map.copy.total_bytes} text="{size(data.map.copy.done_bytes)} von {size(data.map.copy.total_bytes)}" />
        {:else if data.map.copy?.state === 'failed'}
          <Note alert>{data.map.copy.error}</Note>
        {/if}
        {#if data.s3}
          {#if data.map.copy?.state === 'done'}<Note icon="check">Alles kopiert: {count(data.map.copy.files, 'Datei', 'Dateien')}, {size(data.map.copy.total_bytes)}.</Note>{/if}
          <Choice label="Woher kommen die Karten?" disabled={maps.busy} bind:value={() => source, (value) => chooseSource(value, data, reload)} options={[
            { value: 'folder', text: 'Vom Server', hint: 'Aus dem Ordner mit den Kartendaten' },
            { value: 's3', text: 'Aus dem S3-Speicher', hint: data.map.source === 's3' || data.map.copy?.state === 'done' ? 'Die Kopie dort' : 'Kopiere sie zuerst dorthin' },
          ]} />
          <Button disabled={maps.busy || data.map.copy?.state === 'running'} onclick={() => change(maps, reload, 'map/copy', {})}>In den S3-Speicher kopieren</Button>
        {:else}
          <p class="soft">Sie kommen aus dem Ordner auf dem Server.</p>
        {/if}
      </Section>

      <Section title="Bilder">
        {#if pictures.message}<Note alert>{pictures.message}</Note>{/if}
        {const total = $derived(data.pictures.database.count + data.pictures.s3.count)}
        {const here = $derived(data.pictures[data.pictures.store])}
        {#if data.pictures.left > data.pictures.problems}
          <Progress label={data.pictures.is_paused ? 'Umzug angehalten' : 'Bilder ziehen um'} value={here.count} max={total} text="{here.count.toLocaleString('de-DE')} von {total.toLocaleString('de-DE')}" />
          <Button disabled={pictures.busy} onclick={() => change(pictures, reload, 'pictures/pause', { paused: !data.pictures.is_paused })}>{data.pictures.is_paused ? 'Umzug fortsetzen' : 'Umzug anhalten'}</Button>
          <p class="soft">Alle Bilder bleiben dabei sichtbar.</p>
        {:else if total}
          <p>{total === 1 ? 'Das eine Bild liegt' : `Alle ${count(total - data.pictures.problems, 'Bild', 'Bilder')} liegen`} {PLACE[data.pictures.store]} ({size(here.bytes)}).</p>
        {:else}
          <p class="soft">Es gibt noch keine Bilder.</p>
        {/if}
        {#if data.pictures.problems}
          <Note icon="warning" title="{count(data.pictures.problems, 'Bild ist', 'Bilder sind')} nicht umgezogen">Die Dateien fehlen oder sind beschädigt. Sie bleiben, wo sie sind. „Umschalten und umziehen“ versucht es noch einmal.</Note>
        {/if}
        {#if data.s3}
          <Choice label="Wo liegen die Bilder?" disabled={pictures.busy} bind:value={store} options={[
            { value: 'database', text: 'In der Datenbank', hint: 'Einfach, und mit jeder Sicherung dabei' },
            { value: 's3', text: 'Im S3-Speicher', hint: 'Für viele Bilder. Sichere den Speicher dann auch' },
          ]} />
          {#if store !== data.pictures.store || data.pictures.problems}
            <Button look="main" disabled={pictures.busy} onclick={() => change(pictures, reload, 'pictures', { store })}>Umschalten und umziehen</Button>
          {/if}
        {:else}
          <p class="soft">Für den Umzug in einen S3-Speicher verbinde ihn zuerst.</p>
        {/if}
      </Section>
    {/snippet}
  </Loaded>
</Page>
