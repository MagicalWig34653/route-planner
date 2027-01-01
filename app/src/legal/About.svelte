<script lang="ts">
  import Loaded from '../ui/Loaded.svelte';
  import Page from '../ui/Page.svelte';
  import Section from '../ui/Section.svelte';
  import { loadOperator, PROJECT } from './operator';

  const SOURCES: { what: string; by: string; href: string; licence?: string; licenceAt?: string }[] = [
    { what: 'Karte, Wege und Orte', by: '© OpenStreetMap-Mitwirkende', href: 'https://www.openstreetmap.org/copyright', licence: 'ODbL', licenceAt: 'https://opendatacommons.org/licenses/odbl/1-0/' },
    { what: 'Gelände', by: 'Mapterhorn und dessen Quellen', href: 'https://mapterhorn.com/attribution' },
    { what: 'Wegedaten und Fahrprofile', by: 'BRouter', href: 'https://github.com/abrensch/brouter', licence: 'MIT' },
    { what: 'Routenrechner', by: 'brouter-rust', href: 'https://github.com/jb381/brouter-rust', licence: 'MIT' },
    { what: 'Satellitenbilder', by: 'EOxCloudless https://cloudless.eox.at by EOX IT Services GmbH (Contains modified Copernicus Sentinel data 2025)', href: 'https://cloudless.eox.at', licence: 'CC BY-NC-SA 4.0', licenceAt: 'https://creativecommons.org/licenses/by-nc-sa/4.0/' },
    { what: 'Land einer Anmeldung', by: 'IP Geolocation by DB-IP', href: 'https://db-ip.com', licence: 'CC BY 4.0', licenceAt: 'https://creativecommons.org/licenses/by/4.0/' },
    { what: 'Schrift der Karte', by: 'Noto Sans', href: 'https://github.com/notofonts/latin-greek-cyrillic', licence: 'SIL Open Font License 1.1', licenceAt: 'https://openfontlicense.org' },
  ];
</script>

{#snippet out(href: string, text: string)}<a {href} target="_blank" rel="noopener">{text}</a>{/snippet}

<Page title="Über diese App">
  <Loaded load={loadOperator}>
    {#snippet children({ version, operator })}
      <p><b>Routenplaner, Version {version}</b><br />Freie Software unter der Lizenz AGPL-3.0, ohne Gewähr.</p>
      <p>{@render out(operator.source_url || PROJECT, 'Quellcode ansehen')}</p>
    {/snippet}
  </Loaded>
  <!-- A file of the image, there also when the server cannot be asked. -->
  <p class="licenses"><a href="/licenses.html" target="_blank">Lizenztexte aller eingebauten Programme</a></p>
  <Section title="Karten und Daten">
    <dl>
      {#each SOURCES as { what, by, href, licence, licenceAt } (what)}
        <div>
          <dt>{what}</dt>
          <dd>{@render out(href, by)}</dd>
          {#if licence}<dd class="soft">Lizenz: {#if licenceAt}{@render out(licenceAt, licence)}{:else}{licence}{/if}</dd>{/if}
        </div>
      {/each}
    </dl>
  </Section>
</Page>

<style>
  p { overflow-wrap: anywhere; }
  .licenses { margin-top: -0.75rem; }
  dl { margin: 0; display: grid; }
  dl > div { padding: 0.6rem 0; }
  dl > div + div { border-top: 1px solid var(--line); }
  dt { font-weight: 700; }
  dd { margin: 0; overflow-wrap: anywhere; }
  /* Easy to hit with a finger, however short the word. */
  a { display: inline-block; padding: 0.55rem 0; }
</style>
