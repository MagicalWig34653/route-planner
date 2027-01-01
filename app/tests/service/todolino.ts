// A stand-in for Todolino on this computer: agreeing in the browser (OAuth with PKCE), the two tools the service
// uses, and a page that shows the cards. Tests never talk to a real board.
import { createHash } from 'node:crypto';
import { createServer, type IncomingMessage } from 'node:http';
import type { AddressInfo } from 'node:net';

export interface Card { projectID: string; title: string; description: string }
const PROJECT = { id: '11111111-1111-4111-8111-111111111111', name: 'Routenplaner' };

const escape = (text: string) => text.replace(/[&<>"]/g, (c) => `&#${c.charCodeAt(0)};`);
const html = (title: string, body: string) => `<!doctype html><html lang="de"><meta charset="utf-8"><meta name="viewport" content="width=device-width">
<title>${title}</title><style>:root{color-scheme:light dark}body{font:16px/1.5 -apple-system,sans-serif;max-width:36rem;margin:2rem auto;padding:0 1rem}
article{border:1px solid #8886;border-radius:12px;padding:1rem 1.2rem}h2{font-size:1.15rem;margin:0 0 .6rem}blockquote{border-left:3px solid #8888;margin:0 0 1rem;padding-left:.8rem;white-space:pre-line}
button{font:inherit;min-height:44px;padding:0 1.2rem}small{opacity:.7}</style><body>${body}</body></html>`;

/** The description as the board shows it: a quote and a list. */
const shown = (text: string) => {
  const [quote, list] = text.split('\n\n');
  return `<blockquote>${escape(quote.replace(/^> ?/gm, ''))}</blockquote><ul>${(list ?? '').split('\n').map((l) => `<li>${escape(l.slice(2))}</li>`).join('')}</ul>`;
};

export async function openTodolino() {
  const cards: Card[] = [];
  const codes = new Map<string, URLSearchParams>();
  let redirects: string[] = [], access = '', refresh = '', issued = 0, revoked = false, down = false;
  const read = (request: IncomingMessage) => new Promise<string>((resolve) => { let body = ''; request.on('data', (d) => (body += d)).on('end', () => resolve(body)); });
  const server = createServer(async (request, response) => {
    const address = new URL(request.url!, url), body = await read(request);
    const json = (status: number, value: unknown) => response.writeHead(status, { 'content-type': 'application/json' }).end(JSON.stringify(value));
    const page = (title: string, content: string) => response.writeHead(200, { 'content-type': 'text/html; charset=utf-8' }).end(html(title, content));
    if (address.pathname === '/oauth/register') {
      redirects = JSON.parse(body).redirect_uris;
      return json(201, { client_id: 'client-1' });
    }
    if (address.pathname === '/oauth/authorize') {
      const asked = address.searchParams;
      if (!redirects.includes(asked.get('redirect_uri')!) || asked.get('code_challenge_method') !== 'S256' || asked.get('resource') !== `${url}/mcp`) return json(400, { error: 'invalid_request' });
      const code = `code-${++issued}`;
      codes.set(code, asked);
      return page('Zugriff erlauben (Ersatz-Todolino)', `<h1>Zugriff erlauben?</h1><p>Der Routenplaner möchte Karten im Projekt „${PROJECT.name}“ anlegen.</p>
        <form action="${escape(asked.get('redirect_uri')!)}"><input type="hidden" name="code" value="${code}"><input type="hidden" name="state" value="${escape(asked.get('state')!)}"><button>Erlauben</button></form>`);
    }
    if (address.pathname === '/oauth/token') {
      const form = new URLSearchParams(body), asked = codes.get(form.get('code') ?? '');
      const allowed = form.get('grant_type') === 'authorization_code'
        ? asked?.get('code_challenge') === createHash('sha256').update(form.get('code_verifier')!).digest('base64url')
        : !revoked && form.get('refresh_token') === refresh;
      if (!allowed) return json(400, { error: 'invalid_grant' });
      codes.delete(form.get('code') ?? '');
      revoked = false;
      access = `access-${++issued}`;
      refresh = `refresh-${issued}`;
      return json(200, { access_token: access, refresh_token: refresh, token_type: 'Bearer', expires_in: 900 });
    }
    if (address.pathname === '/mcp') {
      if (revoked || request.headers.authorization !== `Bearer ${access}`) return json(401, {});
      if (down) return json(500, {});
      const { id, params } = JSON.parse(body);
      if (params.name === 'create_task') cards.push(params.arguments);
      return json(200, { jsonrpc: '2.0', id, result: { content: [{ type: 'text', text: JSON.stringify(params.name === 'list_projects' ? [PROJECT] : { id: 'card' }) }] } });
    }
    if (address.pathname === '/board') {
      return page('Ersatz-Todolino', `<p><small>Ersatz-Todolino, Projekt „${PROJECT.name}“</small></p>${cards.map((c) => `<article><h2>${escape(c.title)}</h2>${shown(c.description)}</article>`).join('')}`);
    }
    json(404, {});
  });
  await new Promise<void>((resolve) => server.listen(0, '127.0.0.1', resolve));
  const url = `http://127.0.0.1:${(server.address() as AddressInfo).port}`;
  return {
    url, cards,
    /** Ended over there. */
    revoke: () => { revoked = true; },
    /** The interface answers with errors, or again properly. */
    fail: (now: boolean) => { down = now; },
    close: () => { server.closeAllConnections(); server.close(); },
  };
}
