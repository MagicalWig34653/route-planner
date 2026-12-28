// Pages on top of the map. The map stays alive underneath, so going back is instant.
//
// Add a page: one line in `views`. The component is loaded when first opened.
import type { Component } from 'svelte';

interface View { path: string; title: string; load: () => Promise<{ default: Component }> }

export const views: View[] = [];

export const location = $state({ path: window.location.pathname });
window.addEventListener('popstate', () => (location.path = window.location.pathname));

export function navigate(path: string) {
  history.pushState(null, '', path);
  location.path = path;
}

export const viewFor = (path: string) => views.find((view) => view.path === path);
