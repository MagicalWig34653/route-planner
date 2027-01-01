// What the pages about training share: which days are shown, what just happened, and what is still being written.
import { session } from '../account/session.svelte';
import { deleteWorkouts } from './api';
import { today, type FormPart } from './plan';

export type Mode = 'week' | 'month' | 'templates';
/** undo: takes back what just happened. */
interface News { text: string; undo?: () => Promise<unknown> }

class Calendar {
  mode = $state<Mode>('week');
  /** The day the shown week or month is about. */
  day = $state(today());
  news = $state.raw<News | null>(null);

  /** Said on the calendar, also after coming back to it from another page. */
  tell(text: string, undo?: News['undo'], day?: string) {
    this.news = { text, undo };
    if (!day) return;
    this.day = day;
    if (this.mode === 'templates') this.mode = 'week';
  }
}
export const calendar = new Calendar();
export const undoAdding = (ids: number[]) => () => deleteWorkouts(ids);

/** A workout as it is in the form. version: the state on the service it began with. */
export interface Draft { name: string; notes: string; day: string; parts: FormPart[]; version?: number }
let draft: { of: string; person: string; content: Draft } | null = null;
const person = () => session.me?.user.email ?? '';
/** Leaving the form does not lose what is in it, as long as the app is open. of: which workout. */
export const keepDraft = (of: string, content: Draft) => { draft = { of, person: person(), content }; };
export const draftOf = (of: string) => (draft?.of === of && draft.person === person() ? draft.content : null);
export const dropDraft = () => { draft = null; };
