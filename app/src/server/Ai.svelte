<script lang="ts">
  // Wishes to the built-in AI: how many each account has a month, and what they cost. Never whose they were or what they said.
  import { api } from '../account/api';
  import { count, monthName } from '../account/format';
  import { Task } from '../account/task.svelte';
  import Field from '../ui/Field.svelte';
  import Form from '../ui/Form.svelte';
  import Loaded from '../ui/Loaded.svelte';
  import Note from '../ui/Note.svelte';
  import Page from '../ui/Page.svelte';
  import Section from '../ui/Section.svelte';

  interface Month { month: string; wishes: number; input_tokens: number; output_tokens: number; cost_micro_usd: number }
  interface Ai { per_month: number; is_standin: boolean; model: string; months: Month[] }

  const task = new Task();
  let limit = $state(''), saved = $state(false);

  const dollars = (micro: number) => `${(micro / 1e6).toLocaleString('de-DE', { minimumFractionDigits: 2, maximumFractionDigits: 4 })} $`;

  async function load() {
    const data = await api<Ai>('GET', '/api/admin/ai');
    limit = String(data.per_month);
    return data;
  }

  async function save(reload: () => Promise<void>) {
    saved = false;
    // An empty field is not a limit of none.
    await api('PUT', '/api/admin/ai', { per_month: /^\d+$/.test(limit.trim()) ? Number(limit) : -1 });
    await reload();
    saved = true;
  }
</script>

<Page title="KI-Wünsche" intro="Bei „Runde finden“ kann man einen Wunsch in Worten schreiben. Die KI versteht ihn, gerechnet wird auf diesem Server." back={{ path: '/server', text: 'Server verwalten' }} need="admin">
  <Loaded {load}>
    {#snippet children(data, reload)}
      {#if data.is_standin}
        <Note icon="spark" title="Zurzeit antwortet eine Probe-KI">Sie kostet nichts und versteht nur einfache Wünsche. Die echte KI antwortet, sobald auf dem Server ein Schlüssel eingetragen ist.</Note>
      {:else}
        <Note icon="spark" title="Es antwortet Claude">Modell {data.model}. An Anthropic gehen der Wunsch und die Namen der Orte in der Nähe, kein Standort und kein Konto.</Note>
      {/if}
      <Form {task} submit={() => save(reload)} action="Sichern">
        <Field label="Wünsche je Konto und Monat" inputmode="numeric" hint="0 schaltet die Wünsche ab. „Runde finden“ ohne KI geht immer." bind:value={limit} />
        {#snippet after()}<p class="soft" role="status">{saved ? 'Gesichert' : ''}</p>{/snippet}
      </Form>
      <Section title="Kosten" hint="Was die Wünsche aller Konten zusammen gekostet haben, in US-Dollar">
        {#if data.months.length}
          <div class="months">
            <table>
              <thead><tr><th scope="col">Monat</th><th scope="col">Wünsche</th><th scope="col">Kosten</th><th scope="col">Je Wunsch</th></tr></thead>
              <tbody>
                {#each data.months as month (month.month)}
                  <tr>
                    <th scope="row">{monthName(month.month)}</th>
                    <td data-column="Wünsche">{month.wishes.toLocaleString('de-DE')}</td>
                    <td data-column="Kosten">{dollars(month.cost_micro_usd)}</td>
                    <td data-column="Je Wunsch">{dollars(month.cost_micro_usd / month.wishes)}</td>
                  </tr>
                {/each}
              </tbody>
            </table>
          </div>
          <p class="soft">Zuletzt {count(data.months[0].wishes, 'Wunsch', 'Wünsche')} mit zusammen {(data.months[0].input_tokens + data.months[0].output_tokens).toLocaleString('de-DE')} Tokens (Einheiten, nach denen Anthropic abrechnet).</p>
        {:else}
          <p class="soft">Noch kein Wunsch.</p>
        {/if}
      </Section>
    {/snippet}
  </Loaded>
</Page>

<style>
  .months { container-type: inline-size; }
  table { width: 100%; border-collapse: collapse; font-variant-numeric: tabular-nums; }
  th, td { padding: 0.55rem 0 0.55rem 0.5rem; text-align: right; border-bottom: 1px solid var(--line); }
  th:first-child { text-align: left; padding-left: 0; }
  thead th { font-size: 0.85em; color: var(--ink-soft); }
  tbody th { font-weight: 400; }
  tbody tr:last-child > * { border: 0; }
  @container (max-width: 19rem) {
    thead { display: none; }
    tr, tbody th, td { display: block; }
    tr { padding: 0.55rem 0; border-bottom: 1px solid var(--line); }
    tr:last-child { border: 0; }
    th, tbody td { padding: 0; border: 0; text-align: left; }
    tbody th { font-weight: 700; }
    td::before { content: attr(data-column) ': '; color: var(--ink-soft); }
  }
</style>
