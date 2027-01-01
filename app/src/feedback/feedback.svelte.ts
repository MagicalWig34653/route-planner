// Whether feedback can be sent here, and the panel for it. Only people with an account are asked for it.
import { api } from '../account/api';
import { location } from '../ui/views.svelte';

export interface Line { label: string; value: string }
export interface Preview { ready: boolean; basic: Line[]; device: Line[] }

/** draft: what was typed stays until it is sent. */
export const feedback = $state({ ready: false, open: false, draft: '', withDevice: true });

// What was typed survives a reload and an ended sign-in, in this tab and for the same person only.
const DRAFT = 'feedback-draft';

export function keepDraft(owner: string | undefined) {
  if (!owner) return;
  try {
    sessionStorage.setItem(DRAFT, JSON.stringify({ owner, text: feedback.draft }));
  } catch { /* no storage: the text stays as long as the page */ }
}

export function restoreDraft(owner: string) {
  try {
    const kept = JSON.parse(sessionStorage.getItem(DRAFT) ?? 'null');
    feedback.draft = kept?.owner === owner ? kept.text : '';
  } catch { /* no storage: nothing was kept */ }
}

export function dropDraft() {
  feedback.draft = '';
  try {
    sessionStorage.removeItem(DRAFT);
  } catch { /* no storage, nothing to forget */ }
}

/** The page and screen a message is sent from. */
export function surroundings() {
  return { page: location.over || location.path, width: window.innerWidth, height: window.innerHeight, theme: matchMedia('(prefers-color-scheme: dark)').matches ? 'dark' : 'light' };
}

export const preview = (at = surroundings()) => api<Preview>('GET', `/api/feedback?${new URLSearchParams(Object.entries(at).map(([k, v]) => [k, String(v)]))}`);

/** Asked once after signing in, and again when an admin changed something. */
export async function lookForFeedback() {
  feedback.ready = await preview().then((p) => p.ready, () => false);
}
