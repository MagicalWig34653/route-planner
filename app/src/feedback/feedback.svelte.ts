// Whether feedback can be sent here, and the panel for it. Only people with an account are asked for it.
import { api } from '../account/api';
import { location } from '../ui/views.svelte';

export interface Line { label: string; value: string }
export interface Preview { ready: boolean; basic: Line[]; device: Line[] }

/** draft: what was typed stays until it is sent. */
export const feedback = $state({ ready: false, open: false, draft: '', withDevice: true });

/** The page and screen a message is sent from. */
export function surroundings() {
  return { page: location.path, width: window.innerWidth, height: window.innerHeight, theme: matchMedia('(prefers-color-scheme: dark)').matches ? 'dark' : 'light' };
}

export const preview = (at = surroundings()) => api<Preview>('GET', `/api/feedback?${new URLSearchParams(Object.entries(at).map(([k, v]) => [k, String(v)]))}`);

/** Asked once after signing in, and again when an admin changed something. */
export async function lookForFeedback() {
  feedback.ready = await preview().then((p) => p.ready, () => false);
}
