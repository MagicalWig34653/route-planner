// Something a button starts: whether it is running, and what went wrong.
import { ApiError } from './api';

export class Task {
  busy = $state(false);
  #error = $state<Error | null>(null);

  /** What belongs to no field of the form. */
  get message() {
    return this.#error && !(this.#error instanceof ApiError && this.#error.field) ? this.#error.message : '';
  }

  clear() {
    this.#error = null;
  }

  field(name: string) {
    return this.#error instanceof ApiError && this.#error.field === name ? this.#error.message : '';
  }

  /** Runs once at a time; tells whether it worked. */
  async run(work: () => Promise<unknown>) {
    if (this.busy) return false;
    this.busy = true;
    this.#error = null;
    try {
      await work();
      return true;
    } catch (error) {
      this.#error = error instanceof ApiError ? error : new Error('Das hat nicht geklappt. Lade die Seite neu und versuche es noch einmal.');
      if (!(error instanceof ApiError)) console.error(error);
      return false;
    } finally {
      this.busy = false;
    }
  }
}
