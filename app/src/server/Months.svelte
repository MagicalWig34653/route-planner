<script lang="ts">
  // Amounts of data month by month. Too narrow for columns, as with very large text, every month becomes a block.
  import { monthName, size } from '../account/format';

  /** The names of the two columns, and the months, latest first. */
  let { columns, months }: { columns: [string, string]; months: { month: string; bytes: [number, number] }[] } = $props();
</script>

{#if months.length}
  <div>
    <table>
      <thead><tr><th scope="col">Monat</th>{#each columns as column (column)}<th scope="col">{column}</th>{/each}</tr></thead>
      <tbody>
        {#each months as { month, bytes } (month)}
          <tr><th scope="row">{monthName(month)}</th>{#each columns as column, i (column)}<td data-column={column}>{size(bytes[i])}</td>{/each}</tr>
        {/each}
      </tbody>
    </table>
  </div>
{:else}
  <p class="soft">Noch nichts gezählt.</p>
{/if}

<style>
  div { container-type: inline-size; }
  table { width: 100%; border-collapse: collapse; font-variant-numeric: tabular-nums; }
  th, td { padding: 0.55rem 0 0.55rem 0.5rem; text-align: right; border-bottom: 1px solid var(--line); }
  th:first-child { text-align: left; padding-left: 0; }
  thead th { font-size: 0.85em; color: var(--ink-soft); }
  tbody th { font-weight: 400; }
  tbody tr:last-child > * { border: 0; }
  @container (max-width: 16rem) {
    thead { display: none; }
    tr, tbody th, td { display: block; }
    tr { padding: 0.55rem 0; border-bottom: 1px solid var(--line); }
    tr:last-child { border: 0; }
    th, tbody td { padding: 0; border: 0; text-align: left; }
    tbody th { font-weight: 700; }
    td::before { content: attr(data-column) ': '; color: var(--ink-soft); }
  }
</style>
