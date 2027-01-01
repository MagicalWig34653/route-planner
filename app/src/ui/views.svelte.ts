// Pages on top of the map. The map stays alive underneath, so going back is instant.
//
// Add a page: one line in `views`. The component is loaded when first opened.
import type { Component } from 'svelte';

interface View { path: string; title: string; /** Lies over the page it was opened from, which stays with everything typed there. */ isOver?: boolean; load: () => Promise<{ default: Component }> }

export const views: View[] = [
  { path: '/login', title: 'Anmelden', load: () => import('../account/Login.svelte') },
  { path: '/invite', title: 'Konto anlegen', load: () => import('../account/Join.svelte') },
  { path: '/setup', title: 'Anmeldung einrichten', load: () => import('../account/Join.svelte') },
  { path: '/reset', title: 'Neues Passwort', load: () => import('../account/Reset.svelte') },
  { path: '/welcome', title: 'Wir sind umgezogen', load: () => import('../account/Welcome.svelte') },
  { path: '/oauth/authorize', title: 'KI verbinden', load: () => import('../account/Connect.svelte') },
  { path: '/routes', title: 'Routen', load: () => import('../routes/Routes.svelte') },
  { path: '/training', title: 'Training', load: () => import('../training/Training.svelte') },
  { path: '/training/workout', title: 'Training', load: () => import('../training/WorkoutPage.svelte') },
  { path: '/training/edit', title: 'Training', load: () => import('../training/EditPage.svelte') },
  { path: '/ride', title: 'Ausfahrt', load: () => import('../rides/RidePage.svelte') },
  { path: '/together', title: 'Zusammen planen', load: () => import('../together/JoinPlanning.svelte') },
  { path: '/groups', title: 'Gruppen', load: () => import('../groups/GroupList.svelte') },
  { path: '/group', title: 'Gruppe', load: () => import('../groups/GroupPage.svelte') },
  { path: '/account', title: 'Konto', load: () => import('../account/Account.svelte') },
  { path: '/server', title: 'Server verwalten', load: () => import('../server/Overview.svelte') },
  { path: '/server/accounts', title: 'Konten', load: () => import('../server/Accounts.svelte') },
  { path: '/server/mail', title: 'Mails', load: () => import('../server/Mail.svelte') },
  { path: '/server/ai', title: 'KI-Wünsche', load: () => import('../server/Ai.svelte') },
  { path: '/server/storage', title: 'Speicher', load: () => import('../server/Storage.svelte') },
  { path: '/server/feedback', title: 'Rückmeldungen', load: () => import('../server/Feedback.svelte') },
  { path: '/server/operator', title: 'Angaben zum Betreiber', load: () => import('../server/Operator.svelte') },
  { path: '/server/address', title: 'Adresse umziehen', load: () => import('../server/Address.svelte') },
  { path: '/operator', title: 'Betreiber und Datenschutz', isOver: true, load: () => import('../legal/OperatorPage.svelte') },
  { path: '/about', title: 'Über diese App', isOver: true, load: () => import('../legal/About.svelte') },
];

export const viewFor = (path: string) => views.find((view) => view.path === path);

/** over: the page on top of the one at `path`. Opened directly, it is the page itself. */
export const location = $state({ path: window.location.pathname, search: window.location.search, hash: window.location.hash, over: '' });
function read() {
  const { pathname: path, search, hash } = window.location;
  if (viewFor(path)?.isOver && !viewFor(location.path)?.isOver) location.over = path;
  else Object.assign(location, { path, search, hash, over: '' });
}
window.addEventListener('popstate', read);
window.addEventListener('hashchange', read);

export function navigate(path: string) {
  history.pushState(null, '', path);
  read();
}

/** For links inside the app; with a key held they open elsewhere, as everywhere. */
export function follow(event: MouseEvent, path: string) {
  if (event.metaKey || event.ctrlKey || event.shiftKey) return;
  event.preventDefault();
  navigate(path);
}
