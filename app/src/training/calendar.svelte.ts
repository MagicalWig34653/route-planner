// What the pages about training share: which days are shown, what just happened, and what is still being written.
import { session } from '../account/session.svelte';
import { deleteWorkouts } from './api';
import { stored } from './draft';
import { today } from './plan';

export type Mode = 'week' | 'month' | 'templates';
/** undo: takes back what just happened. */
interface News { text: string; undo?: () => Promise<unknown> }

const VIEW = 'training-view';
/** What was shown before this page was loaded again. */
const before = stored<{ mode: Mode; day: string }>(() => sessionStorage, VIEW);

class Calendar {
  #mode = $state<Mode>(before.mode ?? 'week');
  #day = $state(before.day ?? today());
  #news = $state.raw<(News & { person: string }) | null>(null);

  /** Only for the person who did it: somebody else may have signed in since. */
  get news(): News | null { return this.#news?.person === person() ? this.#news : null; }
  set news(news: News | null) { this.#news = news && { ...news, person: person() }; }

  get mode() { return this.#mode; }
  /** The day the shown week or month is about. */
  get day() { return this.#day; }
  show(mode: Mode, day = this.#day) {
    this.#mode = mode;
    this.#day = day;
    try {
      sessionStorage.setItem(VIEW, JSON.stringify({ mode, day }));
    } catch { /* no storage: loaded again it starts with this week */ }
  }

  /** Said on the calendar, also after coming back to it from another page. */
  tell(text: string, undo?: News['undo'], day?: string) {
    this.news = { text, undo };
    if (day) this.show(this.#mode === 'templates' ? 'week' : this.#mode, day);
  }
}
const person = () => session.me?.user.email ?? '';
export const calendar = new Calendar();
export const undoAdding = (ids: number[]) => () => deleteWorkouts(ids);
