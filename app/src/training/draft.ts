// What somebody is writing in the form of a workout.
import { session } from '../account/session.svelte';
import { newKey, type FormPart } from './plan';

const DRAFT = 'workout-draft';
const person = () => session.me?.user.email ?? '';
/** What was written down as JSON, or nothing. */
export function stored<Value>(storage: () => Storage, key: string): Partial<Value> {
  try {
    return JSON.parse(storage().getItem(key) ?? 'null') ?? {};
  } catch {
    return {};
  }
}

/** A workout as it is in the form. version: the state on the service it began with; request: marks a new one, so that it is added once. */
export interface Draft { name: string; notes: string; day: string; parts: FormPart[]; version?: number; request: string }
/** of: which workout; asked: the day the form was opened for. */
interface Kept { of: string; asked: string | null; person: string; content: Draft }

/** What is in the form stays on this device until it is saved, even when the browser closes the app. Signing out removes it (session.svelte.ts). */
export function keepDraft(of: string, asked: string | null, content: Draft) {
  try {
    localStorage.setItem(DRAFT, JSON.stringify({ of, asked, person: person(), content } satisfies Kept));
  } catch { /* no storage: it stays as long as the form is open */ }
}
export function draftOf(of: string, asked: string | null): Draft | null {
  const draft = stored<Kept>(() => localStorage, DRAFT);
  if (!draft.content || draft.of !== of || draft.person !== person()) return null;
  const { content } = draft;
  // Keys are counted anew each time the app is loaded.
  const parts = content.parts.map((part) => ({ ...part, key: newKey(), steps: part.steps.map((step) => ({ ...step, key: newKey() })) }));
  return { ...content, parts, day: asked && asked !== draft.asked ? asked : content.day };
}
export function dropDraft() {
  try {
    localStorage.removeItem(DRAFT);
  } catch { /* no storage, nothing to drop */ }
}
