<script lang="ts">
  // One tour of a group on a map: from the meeting point on. Leaders approve it or give it back.
  import { api } from '../account/api';
  import { Task } from '../account/task.svelte';
  import { metres, length as far, duration } from '../planner/words';
  import FolderField from '../routes/FolderField.svelte';
  import RideLayout from '../rides/RideLayout.svelte';
  import RideMap from '../rides/RideMap.svelte';
  import { downloadWay } from '../rides/words';
  import Button from '../ui/Button.svelte';
  import Field from '../ui/Field.svelte';
  import Form from '../ui/Form.svelte';
  import Note from '../ui/Note.svelte';
  import Sheet from '../ui/Sheet.svelte';
  import { askToSignIn } from '../account/session.svelte';
  import { navigate } from '../ui/views.svelte';
  import type { FullTour } from './api';
  import { fileName } from './words';

  let { id }: { id: number } = $props();
  type Ask = 'approve' | 'return' | 'file' | 'remove';
  const TITLES: Record<Ask, string> = { approve: 'Tour freigeben', return: 'Tour zurückgeben', file: 'In Ordner legen', remove: 'Tour löschen' };
  const task = new Task();
  let tour = $state.raw<FullTour>();
  let problem = $state(''), signedOut = $state(false);
  let asked = $state<Ask>('approve'), open = $state(false), folder = $state<number | null>(null), reason = $state('');

  async function load() {
    problem = '';
    try {
      tour = await api<FullTour>('GET', `/api/tours/${id}`);
    } catch (error) {
      const code = (error as { code?: string }).code;
      signedOut = code === 'not_signed_in';
      problem = code === 'not_found' ? 'Diese Tour gibt es nicht, oder du darfst sie nicht sehen.' : (error as Error).message;
    }
  }
  void load();

  function ask(what: Ask) {
    asked = what;
    folder = tour!.folder_id;
    reason = '';
    task.clear();
    open = true;
  }
  async function answered() {
    await load();
    open = false;
  }
  const marks = $derived(tour ? [{ at: tour.course[0], text: 'Treffpunkt', you: true }] : []);
</script>

{#snippet map()}
  <RideMap long={tour!.course} {marks} />
{/snippet}

<RideLayout title={tour?.name ?? 'Tour'} back={tour ? { path: `/group#id=${tour.group_id}`, text: tour.group } : { path: '/groups', text: 'Gruppen' }} map={tour ? map : undefined}>
  {#if problem}
    <Note alert>{problem}</Note>
    {#if signedOut}<Button look="main" onclick={askToSignIn}>Anmelden</Button>{:else}<Button onclick={load}>Erneut versuchen</Button>{/if}
  {:else if !tour}
    <div role="status"><span class="visually-hidden">Wird geladen …</span><i class="waiting"></i><i class="waiting"></i></div>
  {:else}
    {#if tour.state === 'approved'}
      <Note icon="check">Alle in der Gruppe sehen diese Tour.</Note>
    {:else if tour.state === 'returned'}
      <Note icon="warning">Zurückgegeben: {tour.reason}</Note>
    {:else}
      <Note icon="lock" title="Wartet auf Freigabe">Bis dahin sehen sie nur {tour.is_yours ? 'du' : tour.by} und wer für die Gruppe verantwortlich ist.</Note>
    {/if}
    <section aria-label="Treffpunkt">
      <p class="soft">Treffpunkt</p>
      <h2>{tour.meeting_point}</h2>
    </section>
    <p>{far(tour.length_m)}{tour.climb_m === null ? '' : `, ${metres(tour.climb_m)} bergauf`}, etwa {duration(tour.minutes)}<br />
      <span class="soft">{tour.bike === 'gravel' ? 'Gravel' : 'Rennrad'} · vorgeschlagen von {tour.is_yours ? 'dir' : tour.by}{tour.folder_id !== null ? ` · Ordner ${tour.folders.find((f) => f.id === tour!.folder_id)?.name}` : ''}</span></p>
    {#if tour.is_leader && tour.state === 'proposed'}
      <Button look="main" icon="check" onclick={() => ask('approve')}>Freigeben</Button>
      <Button onclick={() => ask('return')}>Zurückgeben</Button>
    {/if}
    <Button icon="download" onclick={() => downloadWay(tour!.name, tour!.course, fileName(tour!.name))}>Als GPX laden</Button>
    {#if tour.is_leader && tour.state === 'approved' && tour.folders.length}<Button icon="folder" onclick={() => ask('file')}>In Ordner legen</Button>{/if}
    {#if tour.is_leader || tour.is_yours}<Button look="danger" icon="trash" onclick={() => ask('remove')}>Tour löschen</Button>{/if}
  {/if}
</RideLayout>

<Sheet title={TITLES[asked]} bind:open>
  {#if tour}
    {#if asked === 'approve'}
      <p>Dann sehen alle in „{tour.group}“ die Tour ab dem Treffpunkt.</p>
      <Form {task} action="Freigeben" submit={async () => { await api('POST', `/api/tours/${id}/approve`, { folder_id: folder }); await answered(); }}>
        <FolderField folders={tour.folders} bind:value={folder} />
      </Form>
    {:else if asked === 'return'}
      <Form {task} action="Zurückgeben" submit={async () => { await api('POST', `/api/tours/${id}/return`, { reason }); await answered(); }}>
        <Field label="Grund" lines={3} maxlength={500} bind:value={reason} hint="Liest {tour.by}." error={task.field('reason')} />
      </Form>
    {:else if asked === 'file'}
      <Form {task} action="Sichern" submit={async () => { await api('PATCH', `/api/tours/${id}`, { folder_id: folder }); await answered(); }}>
        <FolderField folders={tour.folders} bind:value={folder} />
      </Form>
    {:else}
      <p>„{tour.name}“ verschwindet aus der Gruppe. Die Route selbst bleibt bei {tour.is_yours ? 'dir' : tour.by}.</p>
      <Form {task} danger action="Löschen" submit={async () => { const group = tour!.group_id; await api('DELETE', `/api/tours/${id}`); open = false; navigate(`/group#id=${group}`); }} />
    {/if}
  {/if}
</Sheet>

<style>
  h2 { font-size: 1.3rem; overflow-wrap: anywhere; }
  section { display: grid; gap: 0.3rem; }
  .waiting { height: 3rem; margin-bottom: 0.8rem; }
</style>
