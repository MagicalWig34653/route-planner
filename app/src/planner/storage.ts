// The current plan stays in this browser, so closing the page loses nothing.
import type { Line, Plan } from './types';

export interface Saved { plan: Plan; lines: [string, Line][] }
const STORE = 'plans', CURRENT = 'current';

function run<T>(mode: IDBTransactionMode, action: (store: IDBObjectStore) => IDBRequest<T>): Promise<T> {
  return new Promise((resolve, reject) => {
    const opening = indexedDB.open('route-planner', 1);
    opening.onupgradeneeded = () => opening.result.createObjectStore(STORE);
    opening.onerror = () => reject(opening.error);
    opening.onsuccess = () => {
      const database = opening.result, request = action(database.transaction(STORE, mode).objectStore(STORE));
      request.onsuccess = () => resolve(request.result);
      request.onerror = () => reject(request.error);
      request.transaction!.oncomplete = () => database.close();
    };
  });
}

// Private windows may refuse storage. Planning works without it.
export const store = (saved: Saved) => run('readwrite', (plans) => plans.put(saved, CURRENT)).then(() => true, () => false);
export const restore = () => run<Saved | undefined>('readonly', (plans) => plans.get(CURRENT)).catch(() => undefined);
