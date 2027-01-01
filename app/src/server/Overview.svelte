<script lang="ts">
  import { api } from '../account/api';
  import { count, country, size } from '../account/format';
  import CountryCredit from '../legal/CountryCredit.svelte';
  import { FIELDS, type Operator } from '../legal/operator';
  import Loaded from '../ui/Loaded.svelte';
  import Note from '../ui/Note.svelte';
  import Page from '../ui/Page.svelte';
  import Row from '../ui/Row.svelte';
  import Section from '../ui/Section.svelte';
  import Months from './Months.svelte';

  interface Overview {
    accounts: { total: number; admins: number; active_30_days: number };
    routes: number;
    traffic: { month: string; map_bytes: number; other_bytes: number }[];
    storage: { database_bytes: number; map_bytes: number; months: { month: string; server_bytes: number; s3_bytes: number }[] };
    version: string; your_address: string; your_country: string; countries_known: boolean; operator_missing: (keyof Operator)[];
  }

  // Asked beside the rest: Todolino may be slow, and the page does not wait for it.
  let feedback = $state<{ connected: boolean; broken?: boolean; unreachable?: boolean }>();
  function load() {
    api<NonNullable<typeof feedback>>('GET', '/api/admin/feedback').then((state) => (feedback = state), () => {});
    return api<Overview>('GET', '/api/admin/overview');
  }
  const trouble = $derived(feedback?.broken ? 'Todolino nimmt nichts mehr an. Niemand kann gerade Rückmeldung senden: Öffne „Rückmeldungen“ und verbinde neu.'
    : feedback?.unreachable ? 'Todolino antwortet gerade nicht, Rückmeldungen kommen zurzeit nicht an.' : '');
</script>

<Page title="Server verwalten" back={{ path: '/account', text: 'Konto' }} need="admin">
  <Loaded {load}>
    {#snippet children(data)}
      {#if trouble}<Note alert>{trouble}</Note>{/if}
      {#if data.operator_missing.length}<Note icon="warning" title="Angaben über dich und die Daten fehlen">Für die Seite „Betreiber und Datenschutz“ fehlt noch: {data.operator_missing.map((name) => FIELDS[name]).join(', ')}.</Note>{/if}
      <ul>
        <Row icon="lock" title="Angaben zum Betreiber" text={data.operator_missing.length ? 'Noch nicht vollständig' : 'Vollständig. Alle können es lesen.'} href="/server/operator" />
        <Row icon="person" title="Konten" text="{count(data.accounts.total, 'Konto', 'Konten')}, davon {data.accounts.active_30_days.toLocaleString('de-DE')} in den letzten 30 Tagen aktiv" href="/server/accounts" />
        <Row icon="spark" title="KI-Wünsche" text="Grenze je Konto und Kosten" href="/server/ai" />
        <Row icon="mail" title="Mails" text="Für Einladungen, Codes und Passwörter" href="/server/mail" />
        <Row icon="chat" title="Rückmeldungen" text="Was Leute schreiben, als Karten in Todolino" href="/server/feedback" />
        <Row icon="server" title="Speicher" text="Karten {size(data.storage.map_bytes)}, Datenbank {size(data.storage.database_bytes)}" href="/server/storage" />
        <Row icon="folder" title="Gesicherte Routen" text="{data.routes.toLocaleString('de-DE')} insgesamt. Welche das sind, sieht nur, wem sie gehören." />
        <Row icon="link" title="Adresse umziehen" text={window.location.host} href="/server/address" />
      </ul>

      <Section title="Übertragene Daten" hint="Was der Server an alle zusammen geschickt hat">
        <Months columns={['Karten', 'Anderes']} months={data.traffic.map(({ month, map_bytes, other_bytes }) => ({ month, bytes: [map_bytes, other_bytes] }))} />
      </Section>

      <Section title="Belegter Speicher" hint="Karten, Datenbank und Bilder, wie zuletzt in jedem Monat gemessen">
        <Months columns={['Server', 'S3-Speicher']} months={data.storage.months.map(({ month, server_bytes, s3_bytes }) => ({ month, bytes: [server_bytes, s3_bytes] }))} />
      </Section>

      <Section title="Verbindung" hint="Hinter einem Proxy muss hier deine eigene Adresse stehen. Sonst zählen Fehlversuche für alle zusammen.">
        <ul>
          <Row title={data.your_address} text="So sieht dich der Server{data.countries_known ? ` · ${country(data.your_country)}` : ''}" />
          <Row title="Version {data.version}" text="Aktualisiert wird auf dem Server mit dem Skript update.sh" />
        </ul>
        {#if data.countries_known}<CountryCredit />{:else}
          <Note icon="warning" title="Länder sind unbekannt">Anmeldungen aus einem neuen Land fallen nicht auf, weil dem Server die Länderliste fehlt. Sie kommt mit dem nächsten Update.</Note>
        {/if}
      </Section>
    {/snippet}
  </Loaded>
</Page>
