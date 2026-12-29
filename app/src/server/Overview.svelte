<script lang="ts">
  import { api } from '../account/api';
  import { count, country, monthName, size } from '../account/format';
  import Loaded from '../ui/Loaded.svelte';
  import Note from '../ui/Note.svelte';
  import Page from '../ui/Page.svelte';
  import Row from '../ui/Row.svelte';
  import Section from '../ui/Section.svelte';

  interface Overview {
    accounts: { total: number; admins: number; active_30_days: number };
    routes: number;
    traffic: { month: string; map_bytes: number; other_bytes: number }[];
    storage: { database_bytes: number };
    version: string; your_address: string; your_country: string; countries_known: boolean;
  }
</script>

<Page title="Server verwalten" back={{ path: '/account', text: 'Konto' }} need="admin">
  <Loaded load={() => api<Overview>('GET', '/api/admin/overview')}>
    {#snippet children(data)}
      <ul>
        <Row icon="person" title="Konten" text="{count(data.accounts.total, 'Konto', 'Konten')}, davon {data.accounts.active_30_days.toLocaleString('de-DE')} in den letzten 30 Tagen aktiv" href="/server/accounts" />
        <Row icon="mail" title="Mails" text="Für Einladungen, Codes und Passwörter" href="/server/mail" />
        <Row icon="server" title="Speicher" text="Karten und Bilder, Datenbank {size(data.storage.database_bytes)}" href="/server/storage" />
        <Row icon="folder" title="Gesicherte Routen" text="{data.routes.toLocaleString('de-DE')} insgesamt. Welche das sind, sieht nur, wem sie gehören." />
        <Row icon="link" title="Adresse umziehen" text={window.location.host} href="/server/address" />
      </ul>

      <Section title="Übertragene Daten" hint="Was der Server an alle zusammen geschickt hat">
        {#if data.traffic.length}
          <table>
            <thead><tr><th scope="col">Monat</th><th scope="col">Karten</th><th scope="col">Anderes</th></tr></thead>
            <tbody>
              {#each data.traffic as row (row.month)}
                <tr><th scope="row">{monthName(row.month)}</th><td>{size(row.map_bytes)}</td><td>{size(row.other_bytes)}</td></tr>
              {/each}
            </tbody>
          </table>
        {:else}
          <p class="soft">Noch nichts gezählt.</p>
        {/if}
      </Section>

      <Section title="Verbindung" hint="Hinter einem Proxy muss hier deine eigene Adresse stehen. Sonst zählen Fehlversuche für alle zusammen.">
        <ul>
          <Row title={data.your_address} text="So sieht dich der Server{data.countries_known ? ` · ${country(data.your_country)}` : ''}" />
          <Row title="Version {data.version}" text="Aktualisiert wird auf dem Server mit dem Skript update.sh" />
        </ul>
        {#if !data.countries_known}
          <Note icon="warning" title="Länder sind unbekannt">Anmeldungen aus einem neuen Land fallen nicht auf, weil dem Server die Länderliste fehlt. Sie kommt mit dem nächsten Update.</Note>
        {/if}
      </Section>
    {/snippet}
  </Loaded>
</Page>

<style>
  table { width: 100%; font-size: min(1rem, 5vw); border-collapse: collapse; font-variant-numeric: tabular-nums; }
  th, td { padding: 0.55rem 0 0.55rem 0.5rem; text-align: right; border-bottom: 1px solid var(--line); }
  th:first-child { text-align: left; padding-left: 0; }
  thead th { font-size: 0.85em; color: var(--ink-soft); }
  tbody th { font-weight: 400; }
  tbody tr:last-child > * { border: 0; }
</style>
