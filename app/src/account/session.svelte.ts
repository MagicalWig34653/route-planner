// Who is signed in. Without an account the app never asks the service, so planning stays private.
import { navigate } from '../ui/views.svelte';
import { api, ApiError } from './api';
import { forgetPersonal } from '../offline/store';
import { dropDraft as dropFeedback } from '../feedback/feedback.svelte';
import { dropDraft as dropWorkout } from '../training/draft';

interface User { name: string; email: string; is_admin: boolean }
/** moved_to: the service has a new address and this is the old one. */
interface Me { user: User; recovery_codes_left: number; moved_to: string | null }

const HINT = 'signed-in';
/** Who it was last time, for pages that open without network. */
const LAST = 'me';
/** undefined: not known yet */
export const session = $state<{ me: Me | null | undefined }>({ me: hinted() ? undefined : null });

function hinted() {
  try {
    return localStorage.getItem(HINT) === 'yes';
  } catch {
    return true;
  }
}

function remember(signedIn: boolean) {
  try {
    if (signedIn) localStorage.setItem(HINT, 'yes');
    else localStorage.removeItem(HINT);
  } catch { /* no storage: the next visit asks the service */ }
}

export function signedOut() {
  session.me = null;
  remember(false);
  try {
    localStorage.removeItem(LAST);
  } catch { /* no storage, nothing to forget */ }
  forget();
}

/** Saved routes and rides on this device belong to whoever was signed in. */
function forget() {
  try {
    localStorage.removeItem('saved-route');
  } catch { /* no storage, nothing to forget */ }
  void forgetPersonal().catch(() => {});
}

function last(): Me | null {
  try {
    return JSON.parse(localStorage.getItem(LAST) ?? 'null');
  } catch {
    return null;
  }
}

/** Asks the service. Without a connection somebody who was signed in stays so. */
export async function loadSession() {
  try {
    const before = last();
    session.me = await api<Me>('GET', '/api/me');
    remember(true);
    // Somebody else signed in without the one before signing out.
    if (before && before.user.email !== session.me.user.email) {
      forget();
      dropWorkout();
    }
    try {
      localStorage.setItem(LAST, JSON.stringify(session.me));
    } catch { /* no storage: without network the pages ask to try again */ }
  } catch (error) {
    if (error instanceof ApiError && error.code === 'offline' && hinted() && last()) session.me = last();
    else if (!(error instanceof ApiError) || error.status !== 401) throw error;
  }
}

export async function signOut() {
  await api('POST', '/api/logout', {});
  dropFeedback();
  dropWorkout();
  signedOut();
  navigate('/');
}

/** From the old address of the service to the new one, still signed in. */
export async function goOver() {
  const { url } = await api<{ url: string }>('POST', '/api/move', {});
  window.location.assign(url);
}

let next = '/';

/** To the sign-in and afterwards back to this page. */
export function askToSignIn() {
  next = window.location.pathname + window.location.search + window.location.hash;
  navigate('/login');
}

export async function signedIn(to = next) {
  await loadSession();
  next = '/';
  navigate(to);
}
