// Talks to the service. Its answers are sentences for people, so they are shown as they are.
import { confirmIdentity } from './confirmation.svelte';
import { signedOut } from './session.svelte';

export class ApiError extends Error {
  constructor(message: string, readonly code: string, readonly status = 0, readonly field?: string) {
    super(message);
  }
}

type Method = 'GET' | 'POST' | 'PUT' | 'PATCH' | 'DELETE';

async function request(method: Method, path: string, body?: unknown, signal?: AbortSignal) {
  let response: Response;
  try {
    response = await fetch(path, { method, headers: body === undefined ? {} : { 'content-type': 'application/json' }, body: body === undefined ? undefined : JSON.stringify(body), signal });
  } catch {
    throw new ApiError('Keine Verbindung zum Server. Prüfe dein Internet und versuche es noch einmal.', 'offline');
  }
  const answer = await response.json().catch(() => ({}));
  if (answer.code === 'not_signed_in') signedOut();
  if (!response.ok) throw new ApiError(answer.error ?? 'Der Server antwortet gerade nicht. Versuche es gleich noch einmal.', answer.code ?? 'unknown', response.status, answer.field);
  return answer;
}

/** One request. If the service wants to know again who it is, the person is asked and the request repeated. */
export async function api<Answer = { done: true }>(method: Method, path: string, body?: unknown, signal?: AbortSignal): Promise<Answer> {
  try {
    return await request(method, path, body, signal);
  } catch (error) {
    if (!(error instanceof ApiError) || error.code !== 'confirm_identity') throw error;
    if (!(await confirmIdentity())) throw new ApiError('Abgebrochen. Es wurde nichts geändert.', 'cancelled');
    return request(method, path, body, signal);
  }
}
