<script module lang="ts">
  /** Outline icons on a 24 px grid, all with the same stroke. */
  const PATHS = {
    search: 'M11 4a7 7 0 1 0 0 14 7 7 0 0 0 0-14ZM16.2 16.2 21 21',
    layers: 'm12 3 9 5-9 5-9-5ZM3 12.5l9 5 9-5',
    undo: 'M8 4 4 8l4 4M4 8h10a6 6 0 0 1 0 12h-4',
    redo: 'm16 4 4 4-4 4M20 8H10a6 6 0 0 0 0 12h4',
    download: 'M12 3v12M7 10.5l5 5 5-5M4 20h16',
    link: 'M10 14a4.5 4.5 0 0 0 6.4 0l3.2-3.2a4.5 4.5 0 0 0-6.4-6.4L12 5.6M14 10a4.5 4.5 0 0 0-6.4 0l-3.2 3.2a4.5 4.5 0 0 0 6.4 6.4l1.2-1.2',
    close: 'M6 6l12 12M18 6 6 18',
    trash: 'M4 7h16M9 7V4h6v3M6.5 7l1 13h9l1-13M10 11v5M14 11v5',
    lock: 'M6 11h12v9H6ZM8.5 11V8a3.5 3.5 0 0 1 7 0v3',
    unlock: 'M6 11h12v9H6ZM8.5 11V7.5a3.5 3.5 0 0 1 6.7-1.4',
    swap: 'M7 20V5M3.5 8.5 7 5l3.5 3.5M17 4v15M13.5 15.5 17 19l3.5-3.5',
    pencil: 'M4 20l1-4.5L16.5 4 20 7.5 8.5 19ZM14 6.5l3.5 3.5',
    file: 'M6 3h8l5 5v13H6ZM14 3v5h5',
    home: 'M4 11.5 12 4l8 7.5M6.5 10v10h11V10M10.5 20v-5h3v5',
    train: 'M7 4h10a2 2 0 0 1 2 2v9a2 2 0 0 1-2 2H7a2 2 0 0 1-2-2V6a2 2 0 0 1 2-2ZM5 11h14M8.5 14h.01M15.5 14h.01M9 17l-2 4M15 17l2 4',
    loop: 'M20 12a8 8 0 1 1-2.6-5.9M20 3v4.5h-4.5',
    locate: 'M12 5a7 7 0 1 0 0 14 7 7 0 0 0 0-14ZM12 2v3M12 19v3M2 12h3M19 12h3',
    plus: 'M12 5v14M5 12h14',
    split: 'M4 12h5M15 12h5M12 4v3M12 17v3M12 9.5a2.5 2.5 0 1 0 0 5 2.5 2.5 0 0 0 0-5Z',
    more: 'M5 12h.01M12 12h.01M19 12h.01',
    warning: 'M12 4 2.8 20h18.4ZM12 10v4.5M12 17.2h.01',
    check: 'm5 12.5 4.5 4.5L19 7.5',
    chevron: 'm9 5 7 7-7 7',
    share: 'M12 15V3M8 6.5 12 3l4 3.5M6 11v9h12v-9',
    copy: 'M9 9h11v11H9ZM15 9V4H4v11h5',
    person: 'M12 4a4 4 0 1 0 0 8 4 4 0 0 0 0-8ZM4.5 20.5c1-4 4-5.5 7.5-5.5s6.500 1.500 7.500 5.500',
    list: 'M9 6h12M9 12h12M9 18h12M4 6h.01M4 12h.01M4 18h.01',
    drop: 'M12 3.500c4 5 6 7.800 6 10.700a6 6 0 0 1-12 0c0-2.900 2-5.700 6-10.700Z',
  } as const;
  export type IconName = keyof typeof PATHS;
</script>

<script lang="ts">
  let { name }: { name: IconName } = $props();
</script>

<svg viewBox="0 0 24 24" aria-hidden="true"><path d={PATHS[name]} /></svg>

<style>
  svg { width: 1.35em; height: 1.35em; flex: none; fill: none; stroke: currentColor; stroke-width: 2.2; stroke-linecap: round; stroke-linejoin: round; }
</style>
