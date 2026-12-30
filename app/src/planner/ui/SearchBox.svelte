<script lang="ts">
  import Icon from '../../ui/Icon.svelte';
  import type { Bounds, Hit } from '../../workers/search.worker';
  import type { Planner } from '../planner.svelte';
  import { PLACE_KINDS } from '../words';

  let { planner, bounds, onpick, placeholder: wording = 'Ort oder Straße' }: { planner: Pick<Planner, 'search'>; placeholder?: string; bounds: () => Bounds; onpick: (hit: Hit) => void } = $props();
  let text = $state(''), open = $state(false), failed = $state(false), box: HTMLDivElement;
  let found = $state.raw<{ for: string; here: Hit[]; elsewhere: Hit[] } | null>(null);
  const groups = $derived(found ? [{ title: 'Im Kartenausschnitt', hits: found.here }, { title: 'Weiter weg', hits: found.elsewhere }].filter(({ hits }) => hits.length) : []);
  let question = 0;
  const id = $props.id();
  /** Very large text leaves room for one short word. */
  const placeholder = $derived(parseFloat(getComputedStyle(document.documentElement).fontSize) > 24 ? 'Suche' : wording);

  async function ask() {
    const ticket = ++question, wanted = text.trim();
    open = true;
    failed = false;
    if (wanted.length < 2) { found = null; return; }
    try {
      const answer = await planner.search.find(wanted, bounds());
      if (ticket === question) found = { for: wanted, ...answer };
    } catch {
      if (ticket === question) failed = true;
    }
  }
  function pick(hit: Hit) {
    text = '';
    found = null;
    open = false;
    (document.activeElement as HTMLElement | null)?.blur();
    onpick(hit);
  }
  /** "Straße in Silstedt bei Wernigerode", without saying the same name twice. */
  const about = ({ kind, near, town, name }: Hit) => {
    // The files know the closest place, not the official one. So a village is "near" a town, only a street is "in" its village.
    const inside = kind > 4 && near !== name ? near : null, beside = (kind > 4 ? town : (town ?? near));
    return [PLACE_KINDS[kind], inside && `in ${inside}`, kind > 0 && beside && beside !== name && beside !== inside && `bei ${beside.replace(/^(Stadt|Gemeinde) /, '')}`].filter(Boolean).join(' ');
  };
  function keys(event: KeyboardEvent) {
    const buttons = [...box.querySelectorAll<HTMLElement>('input, .hit')], at = buttons.indexOf(document.activeElement as HTMLElement);
    if (event.key === 'Escape') { open = false; box.querySelector('input')!.focus(); }
    else if (event.key === 'Enter' && at === 0) { const first = groups[0]?.hits[0]; if (first && found?.for === text.trim()) pick(first); }
    else if (event.key === 'ArrowDown' || event.key === 'ArrowUp') buttons[Math.min(buttons.length - 1, Math.max(0, at + (event.key === 'ArrowDown' ? 1 : -1)))]?.focus();
    else return;
    event.preventDefault();
  }
</script>

<!-- svelte-ignore a11y_no_static_element_interactions: arrow keys are an extra, every hit is a button -->
<div class="search" bind:this={box} onkeydown={keys} onfocusout={(event) => { if (event.relatedTarget && !box.contains(event.relatedTarget as Node)) open = false; }}>
  <label for={id}><Icon name="search" /><span class="visually-hidden">Ort oder Straße suchen</span></label>
  <input {id} type="search" {placeholder} autocomplete="off" autocorrect="off" spellcheck="false" enterkeyhint="search" bind:value={text} oninput={ask} onfocus={() => (open = true)} />
  {#if open && text.trim().length > 1}
    <div class="hits" role="region" aria-label="Suchergebnisse" aria-live="polite">
      {#if failed}<p>Die Suche lädt nicht. Prüfe deine Internetverbindung.</p>
      {:else if !found}<span class="visually-hidden">Suche …</span><i class="waiting"></i><i class="waiting"></i>
      {:else if !groups.length}<p>Nichts gefunden für „{found.for}“.</p>{/if}
      {#if !failed}
        {#each groups as { title, hits } (title)}
          <h3>{title}</h3>
          <ul>
            {#each hits as hit (`${hit.lon},${hit.lat},${hit.name}`)}
              <li><button class="hit" type="button" onclick={() => pick(hit)}>{hit.name}<small class="soft">{about(hit)}</small></button></li>
            {/each}
          </ul>
        {/each}
      {/if}
    </div>
  {/if}
</div>

<style>
  .search { position: relative; flex: 1; font-size: min(1rem, 23px); }
  label { position: absolute; left: 0; top: 0; height: 3em; width: 3em; display: grid; place-items: center; color: var(--ink-soft); pointer-events: none; }
  input { width: 100%; height: 3em; border: 0; border-radius: var(--radius-pill); padding: 0 0.6em 0 2.8em; background: var(--search-fill, var(--surface)); box-shadow: var(--search-shadow, var(--shadow), inset 0 0 0 1px var(--floating-edge)); appearance: none; }
  input::placeholder { color: var(--ink-soft); opacity: 1; }
  .hits { position: absolute; z-index: 5; inset: 3.4em 0 auto; max-height: min(26rem, 55dvh); overflow: auto; overscroll-behavior: contain; background: var(--surface); border-radius: var(--radius); box-shadow: 0 4px 24px light-dark(#0d3b4540, #000000a0); padding: 0.6rem 0.9rem; }
  .waiting { height: 1.2rem; margin: 0.6rem 0; }
  .waiting + .waiting { width: 65%; }
  h3 { font-size: 0.85rem; color: var(--ink-soft); margin-top: 0.3rem; }
  p { padding: 0.4rem 0; }
  li + li { border-top: 1px solid var(--line); }
  .hit { width: 100%; min-height: 3.1rem; border: 0; background: none; text-align: left; font-weight: 700; padding: 0.3rem 0; cursor: pointer; overflow-wrap: anywhere; }
  small { display: block; font-weight: 400; }
</style>
