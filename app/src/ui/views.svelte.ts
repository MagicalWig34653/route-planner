// Pages on top of the map. The map stays alive underneath, so going back is instant.
//
// Add a page: one line in `views`. The component is loaded when first opened.
import type { Component } from 'svelte';

interface View { path: string; title: string; load: () => Promise<{ default: Component }> }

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
  { path: '/account', title: 'Konto', load: () => import('../account/Account.svelte') },
  { path: '/server', title: 'Server verwalten', load: () => import('../server/Overview.svelte') },
  { path: '/server/accounts', title: 'Konten', load: () => import('../server/Accounts.svelte') },
  { path: '/server/mail', title: 'Mails', load: () => import('../server/Mail.svelte') },
  { path: '/server/storage', title: 'Speicher', load: () => import('../server/Storage.svelte') },
  { path: '/server/feedback', title: 'Rückmeldungen', load: () => import('../server/Feedback.svelte') },
  { path: '/server/address', title: 'Adresse umziehen', load: () => import('../server/Address.svelte') },
];

export const location = $state({ path: window.location.pathname, hash: window.location.hash });
const read = () => Object.assign(location, { path: window.location.pathname, hash: window.location.hash });
window.addEventListener('popstate', read);
window.addEventListener('hashchange', read);

export function navigate(path: string) {
  history.pushState(null, '', path);
  read();
}

export const viewFor = (path: string) => views.find((view) => view.path === path);
