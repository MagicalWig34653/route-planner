// A mail server that keeps everything it gets.
import { createServer, type AddressInfo } from 'node:net';

interface Mail { to: string; text: string }

function readable(raw: string) {
  const [head, ...rest] = raw.split('\r\n\r\n');
  const body = rest.join('\r\n\r\n');
  if (/content-transfer-encoding: base64/i.test(head)) return Buffer.from(body, 'base64').toString();
  if (!/quoted-printable/i.test(head)) return body;
  return Buffer.from(body.replaceAll('=\r\n', '').replace(/=([0-9A-F]{2})/g, (_, hex) => String.fromCharCode(parseInt(hex, 16))), 'latin1').toString();
}

export async function openMailbox() {
  const mails: Mail[] = [];
  const server = createServer((socket) => {
    socket.on('error', () => {});
    socket.write('220 test\r\n');
    let pending = '', to = '', data: string | null = null;
    socket.on('data', (chunk) => {
      pending += chunk.toString('latin1');
      for (let end; (end = pending.indexOf('\r\n')) >= 0; ) {
        const line = pending.slice(0, end);
        pending = pending.slice(end + 2);
        if (data !== null) {
          if (line === '.') {
            mails.push({ to, text: readable(Buffer.from(data, 'latin1').toString()) });
            data = null;
            socket.write('250 kept\r\n');
          } else data += `${line.replace(/^\./, '')}\r\n`;
        } else if (/^RCPT/i.test(line)) {
          to = line.split(/[<>]/)[1];
          socket.write('250 ok\r\n');
        } else if (/^DATA/i.test(line)) {
          data = '';
          socket.write('354 go\r\n');
        } else if (/^QUIT/i.test(line)) socket.end('221 bye\r\n');
        else socket.write('250 test\r\n');
      }
    });
  });
  await new Promise<void>((ready) => server.listen(0, '127.0.0.1', ready));
  return {
    port: (server.address() as AddressInfo).port,
    close: () => server.close(),
    /** The newest mail to somebody with this text in it. */
    async wait(to: string, part: string) {
      for (let i = 0; i < 200; i++) {
        const found = mails.findLast((mail) => mail.to === to && mail.text.includes(part));
        if (found) {
          const code = found.text.match(/\b\d{6}\b/g)?.at(-1) ?? '';
          return { ...found, code, link: found.text.match(/https?:\S+#\S+/)?.[0] ?? '' };
        }
        await new Promise((next) => setTimeout(next, 50));
      }
      throw new Error(`no mail to ${to} with "${part}" in ${JSON.stringify(mails)}`);
    },
  };
}
