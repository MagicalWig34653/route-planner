// Calls functions inside a web worker as if they were local.

type Actions = Record<string, (...args: never[]) => unknown>;
export type Remote<T extends Actions> = { [K in keyof T]: (...args: Parameters<T[K]>) => Promise<Awaited<ReturnType<T[K]>>> };

interface Answer { id: number; result?: unknown; error?: string }

/** Worker side: answers calls with the given functions. */
export function serve(actions: Actions) {
  self.onmessage = async ({ data: { id, action, args } }) => {
    try {
      const result = await (actions[action] as (...args: unknown[]) => unknown)(...args);
      const transfer = result instanceof ArrayBuffer ? [result] : [];
      self.postMessage({ id, result }, { transfer });
    } catch (error) {
      self.postMessage({ id, error: String((error as Error)?.message ?? error) });
    }
  };
}

/** Ends a worker. Calls it still owes an answer fail. */
export function stop(worker: Worker) {
  worker.terminate();
  worker.onerror?.(new ErrorEvent('error', { message: 'worker was stopped' }));
}

/** Page side. */
export function connect<T extends Actions>(worker: Worker): Remote<T> {
  let broken: Error | undefined;
  const waiting = new Map<number, { resolve: (value: unknown) => void; reject: (error: Error) => void }>();
  let next = 0;
  worker.onmessage = ({ data }: MessageEvent<Answer>) => {
    const call = waiting.get(data.id);
    waiting.delete(data.id);
    if (data.error !== undefined) call?.reject(new Error(data.error));
    else call?.resolve(data.result);
  };
  worker.onerror = (event) => {
    broken = new Error(event.message || 'worker failed to load');
    for (const call of waiting.values()) call.reject(broken);
    waiting.clear();
  };
  return new Proxy({} as Remote<T>, {
    get: (_, action) => (...args: unknown[]) => new Promise((resolve, reject) => {
      if (broken) return reject(broken);
      waiting.set(++next, { resolve, reject });
      worker.postMessage({ id: next, action, args });
    }),
  });
}
