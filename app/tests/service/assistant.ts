// An assistant on this computer, as Claude or ChatGPT: let in through the browser, then using the tools.
import { createHash, randomBytes } from 'node:crypto';
import type { AddressInfo } from 'node:net';
import { createServer } from 'node:http';
import type { Service } from './service';

/** The program of the assistant on this computer: waits for the browser to come back. */
export async function assistant(service: Service, name: string) {
  let came: (query: URLSearchParams) => void;
  const back = new Promise<URLSearchParams>((resolve) => (came = resolve));
  const http = createServer((request, response) => {
    const url = new URL(request.url!, 'http://localhost');
    if (url.pathname === '/callback') came(url.searchParams);
    response.setHeader('content-type', 'text/html; charset=utf-8').end('<h1>Zurück bei der KI</h1>');
  }).listen(0, '127.0.0.1');
  await new Promise((ready) => http.once('listening', ready));
  const redirect_uri = `http://127.0.0.1:${(http.address() as AddressInfo).port}/callback`;
  const { client_id } = await (await fetch(`${service.url}/oauth/register`, { method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify({ client_name: name, redirect_uris: [redirect_uri] }) })).json();
  const verifier = randomBytes(32).toString('base64url');
  const query = new URLSearchParams({ response_type: 'code', client_id, redirect_uri, state: 'abc', code_challenge: createHash('sha256').update(verifier).digest('base64url'), code_challenge_method: 'S256', resource: `${service.url}/mcp` });
  let key = '';
  return {
    page: `${service.url}/oauth/authorize?${query}`,
    back,
    async fetchKeys() {
      const body = new URLSearchParams({ grant_type: 'authorization_code', client_id, redirect_uri, code: (await back).get('code')!, code_verifier: verifier });
      key = (await (await fetch(`${service.url}/oauth/token`, { method: 'POST', body })).json()).access_token;
    },
    async use(tool: string, args = {}) {
      const answer = await fetch(`${service.url}/mcp`, { method: 'POST', headers: { authorization: `Bearer ${key}`, 'content-type': 'application/json' }, body: JSON.stringify({ jsonrpc: '2.0', id: 1, method: 'tools/call', params: { name: tool, arguments: args } }) });
      return answer.ok ? (await answer.json()).result : answer.status;
    },
    close: () => http.close(),
  };
}
