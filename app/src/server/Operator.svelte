<script lang="ts">
  import { api } from '../account/api';
  import { Task } from '../account/task.svelte';
  import { FIELDS, PROJECT, type Operator, type OperatorInfo } from '../legal/operator';
  import Choice from '../ui/Choice.svelte';
  import Field from '../ui/Field.svelte';
  import Form from '../ui/Form.svelte';
  import Loaded from '../ui/Loaded.svelte';
  import Note from '../ui/Note.svelte';
  import Page from '../ui/Page.svelte';
  import Row from '../ui/Row.svelte';
  import Section from '../ui/Section.svelte';

  type Name = keyof Operator;
  const PROVIDER = 'Name und Land, zum Beispiel „Beispiel Hosting, Deutschland“';
  const task = new Task();
  let form = $state({} as Operator), saved = $state(false);

  async function load() {
    const { operator, ...rest } = await api<OperatorInfo>('GET', '/api/admin/operator');
    form = operator;
    return rest;
  }

  const count = (value: number | string | null) => (value === null || value === '' ? null : Number(value));
  async function save(reload: () => Promise<void>) {
    saved = false;
    await api('PUT', '/api/admin/operator', { ...form, access_log_days: count(form.access_log_days), backup_days: count(form.backup_days) });
    await reload();
    saved = true;
  }
</script>

{#snippet field(name: Exclude<Name, 'access_log' | 'access_log_days' | 'backup_days'>, hint?: string, more: object = {})}
  <Field label={FIELDS[name]} {hint} maxlength={300} bind:value={form[name]} error={task.field(name)} {...more} />
{/snippet}

<Page title="Betreiber und Datenschutz" intro="Wer deinen Server benutzt, soll wissen, wer ihn betreibt und was mit den Daten geschieht. Alles, was du hier einträgst, können alle lesen, auch ohne Konto." back={{ path: '/server', text: 'Server verwalten' }} need="admin">
  <Loaded {load}>
    {#snippet children(data, reload)}
      {#if data.missing.length}
        <Note icon="warning" title={data.missing.length === 1 ? 'Eine Angabe fehlt noch' : `${data.missing.length} Angaben fehlen noch`}>{data.missing.map((name) => FIELDS[name]).join(', ')}. Bis dahin steht dort „noch nicht angegeben“.</Note>
      {:else}
        <Note icon="check" title="Alles ausgefüllt">Ändert sich ein Anbieter oder eine Frist, trage es hier nach.</Note>
      {/if}
      <ul><Row icon="person" title="So sehen es alle" text="Die fertige Seite ansehen" href="/operator" /></ul>
      <Form {task} submit={() => save(reload)} action="Sichern">
        <Section title="Wer den Server betreibt">
          {@render field('name', 'Vor- und Nachname, oder Verein mit Vertretung', { autocomplete: 'name' })}
          {@render field('address', 'Straße, Hausnummer, Postleitzahl, Ort. Ein Postfach reicht nicht.', { autocomplete: 'street-address' })}
          {@render field('email', 'Dorthin schreiben Leute, die Fragen zu ihren Daten haben.', { type: 'email', autocomplete: 'email' })}
        </Section>
        <Section title="Wo die Daten liegen">
          {@render field('server_host', `${PROVIDER}. Steht er bei dir: „steht beim Betreiber“`)}
          {#if data.has_mail}{@render field('mail_host', PROVIDER)}{/if}
          {#if data.has_s3}{@render field('storage_host', `${PROVIDER}. Dort liegen Karten oder Bilder.`)}{/if}
          {@render field('outside_eu', 'Nur wenn ein Anbieter außerhalb der EU sitzt: Land und Grundlage der Übermittlung. Sonst leer lassen.')}
        </Section>
        <Section title="Wie lange etwas bleibt">
          <Choice label={FIELDS.access_log} bind:value={form.access_log} options={[
            { value: 'none', text: 'Führt keines', hint: 'So steht es in den Einstellungen des Webservers vor der App' },
            { value: 'days', text: 'Führt eines', hint: 'Mit Internetadresse, Zeitpunkt und aufgerufener Adresse. nginx tut das von sich aus.' },
          ]} />
          {#if task.field('access_log')}<Note alert>{task.field('access_log')}</Note>{/if}
          {#if form.access_log === 'days'}<Field label={FIELDS.access_log_days} inputmode="numeric" hint="Danach sind die Einträge gelöscht." bind:value={() => form.access_log_days ?? '', (value) => (form.access_log_days = value as number)} error={task.field('access_log_days')} />{/if}
          <Field label={FIELDS.backup_days} inputmode="numeric" hint="Danach löschst du sie. Der Server tut das nicht selbst." bind:value={() => form.backup_days ?? '', (value) => (form.backup_days = value as number)} error={task.field('backup_days')} />
        </Section>
        {#if data.has_feedback}
          <Section title="Rückmeldungen">
            {@render field('feedback_host', PROVIDER)}
            {@render field('feedback_assistants', 'Anbieter und Land. Leer lassen, wenn dort keines mitliest.')}
            {@render field('feedback_kept', 'Zum Beispiel „bis sie erledigt sind, höchstens ein Jahr“')}
          </Section>
        {/if}
        <Section title="KI und Quellcode">
          {@render field('admin_assistants', `Anbieter und Land. ${data.has_admin_assistant ? 'Mindestens ein Admin hat eines verbunden.' : 'Leer lassen, wenn kein Admin eines benutzt.'}`)}
          {@render field('source_url', 'Nur wenn du das Programm geändert hast: die Adresse deiner Fassung. Sonst leer lassen.', { type: 'url', placeholder: PROJECT, autocapitalize: 'off', spellcheck: false })}
        </Section>
        {#snippet after()}<p class="soft status" role="status">{saved ? 'Gesichert' : ''}</p>{/snippet}
      </Form>
    {/snippet}
  </Loaded>
</Page>

<style>
  .status:empty { display: none; }
</style>
