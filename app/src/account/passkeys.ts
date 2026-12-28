// Passkeys in the browser. The service sends and gets the JSON form; older browsers cannot convert it on their own.
import { api, ApiError } from './api';

const bytes = (text: string) => Uint8Array.from(atob(text.replace(/-/g, '+').replace(/_/g, '/')), (c) => c.charCodeAt(0));
const text = (buffer: ArrayBuffer | null) => buffer && btoa(String.fromCharCode(...new Uint8Array(buffer))).replace(/\+/g, '-').replace(/\//g, '_').replace(/=+$/, '');

/* eslint-disable @typescript-eslint/no-explicit-any -- the shapes are those of the WebAuthn specification */
interface Options { publicKey: any }

const listed = (credentials: any[] = []) => credentials.map((c) => ({ ...c, id: bytes(c.id) }));

function readable(error: unknown, creating: boolean): Error {
  const name = error instanceof DOMException ? error.name : '';
  if (name === 'InvalidStateError' && creating) return new ApiError('Auf diesem Gerät gibt es schon einen Passkey für dein Konto.', 'exists');
  if (name === 'NotAllowedError' || name === 'AbortError') return new ApiError('Das wurde abgebrochen oder hat zu lange gedauert. Versuche es noch einmal.', 'cancelled');
  return new ApiError('Dieses Gerät oder dieser Browser kann hier keinen Passkey benutzen.', 'unsupported');
}

function available() {
  if (!window.PublicKeyCredential) throw new ApiError('Dieser Browser kann keine Passkeys. Nimm einen aktuellen Browser oder ein anderes Gerät.', 'unsupported');
}

export async function createPasskey({ publicKey: o }: Options) {
  available();
  try {
    const made = (await navigator.credentials.create({
      publicKey: { ...o, challenge: bytes(o.challenge), user: { ...o.user, id: bytes(o.user.id) }, excludeCredentials: listed(o.excludeCredentials) },
    })) as PublicKeyCredential;
    const response = made.response as AuthenticatorAttestationResponse;
    return {
      id: made.id, rawId: text(made.rawId), type: made.type, extensions: {},
      response: { attestationObject: text(response.attestationObject), clientDataJSON: text(response.clientDataJSON), transports: response.getTransports?.() ?? [] },
    };
  } catch (error) {
    throw readable(error, true);
  }
}

async function usePasskey({ publicKey: o }: Options) {
  available();
  try {
    const used = (await navigator.credentials.get({
      publicKey: { ...o, challenge: bytes(o.challenge), allowCredentials: listed(o.allowCredentials), extensions: undefined },
    })) as PublicKeyCredential;
    const response = used.response as AuthenticatorAssertionResponse;
    return {
      id: used.id, rawId: text(used.rawId), type: used.type, extensions: {},
      response: { authenticatorData: text(response.authenticatorData), clientDataJSON: text(response.clientDataJSON), signature: text(response.signature), userHandle: text(response.userHandle) },
    };
  } catch (error) {
    throw readable(error, false);
  }
}

interface Question { flow: string; options: Options }

/** `at`: '/api/login/passkey' or '/api/account/confirm/passkey' */
export async function answerWithPasskey(at: string) {
  const { flow, options } = await api<Question>('POST', `${at}/options`, {});
  await api('POST', at, { flow, credential: await usePasskey(options) });
}

export async function addPasskey(name = '') {
  const { flow, options } = await api<Question>('POST', '/api/account/passkeys/options', {});
  await api('POST', '/api/account/passkeys', { flow, name, credential: await createPasskey(options) });
}
