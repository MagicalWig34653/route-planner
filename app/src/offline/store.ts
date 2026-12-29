// What this device keeps for places without network: saved routes and rides, and the map tiles along them.
const NAME = 'route-planner-offline';
export interface Item<Data = unknown> { key: string; data: Data; tiles: string[] }

let opening: Promise<IDBDatabase> | undefined;
function database() {
  return (opening ??= new Promise<IDBDatabase>((resolve, reject) => {
    const request = indexedDB.open(NAME, 1);
    request.onupgradeneeded = () => {
      request.result.createObjectStore('tiles');
      request.result.createObjectStore('items', { keyPath: 'key' });
    };
    request.onsuccess = () => resolve(request.result);
    request.onerror = () => { opening = undefined; reject(request.error); };
  }));
}

async function run<T>(store: 'tiles' | 'items', mode: IDBTransactionMode, action: (store: IDBObjectStore) => IDBRequest<T> | void): Promise<T> {
  const transaction = (await database()).transaction(store, mode);
  const request = action(transaction.objectStore(store));
  return new Promise((resolve, reject) => {
    transaction.oncomplete = () => resolve(request?.result as T);
    transaction.onerror = transaction.onabort = () => reject(transaction.error);
  });
}

// A private window may refuse storage; then nothing is kept and everything else works.
export const getTile = (key: string) => run<ArrayBuffer | undefined>('tiles', 'readonly', (tiles) => tiles.get(key)).catch(() => undefined);
export const putTile = (key: string, data: ArrayBuffer) => run('tiles', 'readwrite', (tiles) => { tiles.put(data, key); });
export const getItem = <Data>(key: string) => run<Item<Data> | undefined>('items', 'readonly', (items) => items.get(key)).catch(() => undefined);
export const putItem = (item: Item) => run('items', 'readwrite', (items) => { items.put(item); });
export const allItems = () => run<Item[]>('items', 'readonly', (items) => items.getAll()).catch((): Item[] => []);

let forgotten = 0;
/** Changes when everything personal was forgotten; what was under way before must not be written any more. */
export const era = () => forgotten;
/** Signing out: nothing of this person stays. */
export function forgetPersonal() {
  forgotten++;
  return removeItems((key) => key.startsWith('route:') || key.startsWith('ride:'));
}

/** Forgets these, and every tile nothing else needs. */
export async function removeItems(wanted: (key: string) => boolean) {
  const items = await allItems(), gone = items.filter(({ key }) => wanted(key));
  if (!gone.length) return;
  const needed = new Set(items.filter(({ key }) => !wanted(key)).flatMap(({ tiles }) => tiles));
  await run('items', 'readwrite', (store) => { for (const { key } of gone) store.delete(key); });
  await run('tiles', 'readwrite', (store) => { for (const { tiles } of gone) for (const tile of tiles) if (!needed.has(tile)) store.delete(tile); });
}
