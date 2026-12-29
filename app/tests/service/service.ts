// Every test gets the real service with its own database, and people with their own browser and passkeys.
import { execFileSync, spawn } from 'node:child_process';
import { createHmac, randomBytes } from 'node:crypto';
import { closeSync, cpSync, ftruncateSync, mkdirSync, mkdtempSync, openSync, readdirSync, readFileSync, rmSync, writeSync } from 'node:fs';
import { createServer, type AddressInfo } from 'node:net';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { test as base, expect, type Browser, type BrowserContext, type Page } from '@playwright/test';
import { createBucket } from './s3';
import { openMailbox } from './mailbox';
import { createPool } from 'mysql2/promise';

export { expect };

const here = (path: string) => fileURLToPath(new URL(path, import.meta.url));
const PROGRAM = process.env.SERVICE_PROGRAM ?? here('../../../target/debug/route-planner');
const DATABASE = process.env.TEST_DATABASE_URL ?? 'mysql://root:test@127.0.0.1:33317';

const freePort = () => new Promise<number>((resolve) => {
  const server = createServer().listen(0, '127.0.0.1', () => {
    const { port } = server.address() as AddressInfo;
    server.close(() => resolve(port));
  });
});

/** The test data as whole files: kept as ranges of a large file, which are mostly holes here. */
function wholeData(to: string) {
  cpSync(here('../data'), to, { recursive: true, filter: (path) => !path.endsWith('.part') });
  for (const name of readdirSync(here('../data/roads'))) {
    const part = readFileSync(here(`../data/roads/${name}`)), start = 4 + part.readUInt32LE();
    const { size, ranges } = JSON.parse(part.toString('utf8', 4, start)) as { size: number; ranges: [number, number][] };
    const file = openSync(join(to, 'roads', name.replace(/\.part$/, '')), 'w');
    ftruncateSync(file, size);
    let at = start;
    for (const [offset, length] of ranges) at += writeSync(file, part, at, length, offset);
    closeSync(file);
  }
}

async function startService(mapData: boolean) {
  const name = `rp_ui_${randomBytes(6).toString('hex')}`;
  const root = createPool(DATABASE);
  await root.query(`CREATE DATABASE ${name}`);
  const port = await freePort(), url = `http://localhost:${port}`;
  const folder = mkdtempSync(join(tmpdir(), 'route-planner-')), data = join(folder, 'data');
  if (mapData) wholeData(data);
  else mkdirSync(data);
  mkdirSync(join(folder, 'cache'));
  const env = {
    PATH: process.env.PATH, RUST_LOG: 'warn', DATABASE_URL: `${DATABASE}/${name}`,
    ROUTE_PLANNER_LISTEN: `127.0.0.1:${port}`, ROUTE_PLANNER_PUBLIC_URL: url, ROUTE_PLANNER_DATA_KEY: 'ab'.repeat(32),
    ROUTE_PLANNER_APP_DIR: here('../../dist'), ROUTE_PLANNER_DATA_DIR: data, ROUTE_PLANNER_CACHE_DIR: join(folder, 'cache'),
    ROUTE_PLANNER_COUNTRIES: here('../../../crates/server/tests/fixtures/countries.mmdb'),
  };
  const child = spawn(PROGRAM, [], { env, stdio: ['ignore', 'pipe', 'pipe'] });
  let log = '';
  child.stdout.on('data', (d) => (log += d));
  child.stderr.on('data', (d) => (log += d));
  for (let i = 0; !(await fetch(`${url}/ready`).catch(() => null))?.ok; i++) {
    if (i > 1200 || child.exitCode !== null) throw new Error(`the service did not start:\n${log}`);
    await new Promise((next) => setTimeout(next, 50));
  }
  const db = createPool(`${DATABASE}/${name}`);
  return {
    url, port, db,
    log: () => log,
    /** The server is gone, as far as a browser can tell the same as no network. */
    halt: () => new Promise<void>((resolve) => { if (child.exitCode !== null || child.signalCode) return resolve(); child.once('exit', () => resolve()); child.kill('SIGKILL'); }),
    /** Map data put into the S3 storage set up in the app, as from a computer that has it. */
    pushData() {
      const elsewhere = join(folder, 'elsewhere');
      wholeData(elsewhere);
      execFileSync(PROGRAM, ['data', 'push'], { env: { ...env, ROUTE_PLANNER_DATA_DIR: elsewhere }, stdio: 'pipe' });
    },
    /** Address of the first admin's page, as the command on the server prints it. */
    adminLink: () => execFileSync(PROGRAM, ['admin-link'], { env, encoding: 'utf8' }).match(/http\S+#\S+/)![0],
    async stop() {
      child.kill('SIGKILL');
      await db.end();
      await root.query(`DROP DATABASE ${name}`);
      await root.end();
      rmSync(folder, { recursive: true, force: true });
    },
  };
}

/** A browser of its own with a device that holds passkeys and always agrees. */
async function newPerson(browser: Browser, options: object) {
  const context: BrowserContext = await browser.newContext(options);
  const page = await context.newPage();
  const problems: string[] = [];
  page.on('pageerror', (error) => problems.push(error.message));
  const cdp = await context.newCDPSession(page);
  await cdp.send('WebAuthn.enable');
  const add = async () => (await cdp.send('WebAuthn.addVirtualAuthenticator', {
    options: { protocol: 'ctap2', transport: 'internal', hasResidentKey: true, hasUserVerification: true, isUserVerified: true, automaticPresenceSimulation: true },
  })).authenticatorId;
  let authenticatorId = await add();
  return {
    page, context, problems,
    /** Another device: the passkeys made so far are not on it. */
    async changeDevice() {
      await cdp.send('WebAuthn.removeVirtualAuthenticator', { authenticatorId });
      authenticatorId = await add();
    },
    /** Somebody who turns the question of the device down. */
    refuse: (refuses: boolean) => cdp.send('WebAuthn.setUserVerified', { authenticatorId, isUserVerified: !refuses }),
  };
}

export type Person = Awaited<ReturnType<typeof newPerson>>;
export type Service = Awaited<ReturnType<typeof startService>>;

interface Fixtures {
  /** false: a fresh server that has no map data yet. */
  mapData: boolean;
  service: Service;
  mailbox: Awaited<ReturnType<typeof openMailbox>>;
  person: (options?: object) => Promise<Person>;
  /** Mara, the first admin, signed in and on the map. */
  mara: Person;
  bucket: string;
}

export const test = base.extend<Fixtures>({
  mapData: [true, { option: true }],
  service: async ({ mapData }, use, info) => {
    const service = await startService(mapData);
    await use(service);
    if (info.status !== info.expectedStatus) console.log(service.log());
    await service.stop();
  },
  mailbox: async ({}, use) => {
    const mailbox = await openMailbox();
    await use(mailbox);
    mailbox.close();
  },
  person: async ({ browser, contextOptions, viewport, isMobile, hasTouch, userAgent, deviceScaleFactor, colorScheme }, use) => {
    const people: Person[] = [];
    await use(async (options = {}) => {
      const person = await newPerson(browser, { ...contextOptions, viewport, isMobile, hasTouch, userAgent, deviceScaleFactor, colorScheme, locale: 'de-DE', timezoneId: 'Europe/Berlin', serviceWorkers: 'block', ...options });
      people.push(person);
      return person;
    });
    for (const person of people) {
      expect(person.problems).toEqual([]);
      await person.context.close();
    }
  },
  mara: async ({ service, person, mapData }, use) => {
    const mara = await person();
    await joinWithPasskey(mara.page, service.adminLink(), 'Mara', 'mara@example.org');
    await mara.page.getByRole('button', { name: 'Später' }).click();
    // Without map data there is no map to arrive on; the screen says so instead.
    if (mapData) await onMap(mara.page);
    else await expect(mara.page.getByRole('heading', { name: 'Es fehlen Kartendaten' })).toBeVisible();
    await use(mara);
  },
  bucket: async ({}, use) => {
    const name = `rp-ui-${randomBytes(6).toString('hex')}`;
    await createBucket(name);
    await use(name);
  },
});

/** On the map and signed in. */
export const onMap = (page: Page) => expect(page.getByRole('button', { name: 'Deine Routen' })).toBeVisible();
export async function openAccount(page: Page) {
  await page.getByRole('button', { name: 'Deine Routen' }).click();
  await page.getByRole('button', { name: 'Konto', exact: true }).click();
}

/** Fills in the page behind a link and creates a passkey. */
export async function joinWithPasskey(page: Page, link: string, name: string, email: string) {
  await page.goto(link);
  await page.getByLabel('Name').fill(name);
  const address = page.getByLabel('E-Mail');
  if (await address.isEditable()) await address.fill(email);
  await page.getByRole('button', { name: /^(Passkey|Konto) anlegen$/ }).click();
}

/** Through a link handed over, with a password; the address is proven by mail. Returns the secret of the authenticator app. */
export async function joinWithPassword(page: Page, link: string, mailbox: Fixtures['mailbox'], name: string, email: string, password: string) {
  await page.goto(link);
  await page.getByLabel('Name').fill(name);
  await page.getByRole('textbox', { name: 'E-Mail' }).fill(email);
  await page.getByRole('radio', { name: /Mit Passwort/ }).check();
  await page.getByLabel('Passwort', { exact: true }).fill(password);
  await page.getByRole('button', { name: 'Konto anlegen' }).click();
  await expect(page.getByText(email)).toBeVisible();
  await page.getByLabel(/^Code/).fill((await mailbox.wait(email, 'bestätigst du deine Adresse')).code);
  await page.getByRole('button', { name: 'Code bestätigen' }).click();
  const secret = (await page.locator('code').textContent())!;
  await page.getByLabel(/^Code/).fill(appCode(secret));
  await page.getByRole('button', { name: 'Code bestätigen' }).click();
  await page.getByRole('button', { name: 'Ich habe sie gesichert' }).click();
  return secret;
}

export async function signInWithPassword(page: Page, url: string, email: string, password: string) {
  await page.goto(`${url}/login`);
  await page.getByRole('textbox', { name: 'E-Mail' }).fill(email);
  await page.getByLabel('Passwort', { exact: true }).fill(password);
  await page.getByRole('button', { name: 'Mit Passwort anmelden' }).click();
}

/** Somebody Mara invited, signed in and on the map. */
export async function invite(mara: Person, guest: Person, name: string, email: string) {
  const { link } = await call(mara.page, 'POST', '/api/admin/invitations', {});
  await joinWithPasskey(guest.page, link, name, email);
  await guest.page.getByRole('button', { name: 'Ich habe sie gesichert' }).click();
  await onMap(guest.page);
}

/** A request as the signed-in person, for what a test only needs as a starting point. */
export async function call(page: Page, method: string, path: string, body?: unknown) {
  return page.evaluate(async ([method, path, body]) => {
    const answer = await fetch(path as string, { method: method as string, headers: body === undefined ? {} : { 'content-type': 'application/json' }, body: body === undefined ? undefined : JSON.stringify(body) });
    const json = await answer.json();
    if (!answer.ok) throw new Error(`${method} ${path}: ${JSON.stringify(json)}`);
    return json;
  }, [method, path, body] as const);
}

export const useMailbox = (mara: Person, port: number) =>
  call(mara.page, 'PUT', '/api/admin/mail', { host: '127.0.0.1', port, security: 'none', from: 'planer@example.org' });

/** What an authenticator app shows, `later` half minutes from now. */
export function appCode(secret: string, later = 0) {
  let bits = '';
  for (const letter of secret.replaceAll(' ', '')) bits += 'ABCDEFGHIJKLMNOPQRSTUVWXYZ234567'.indexOf(letter).toString(2).padStart(5, '0');
  const key = Buffer.from(bits.match(/.{8}/g)!.map((b) => parseInt(b, 2)));
  const step = Buffer.alloc(8);
  step.writeBigUInt64BE(BigInt(Math.floor(Date.now() / 30_000) + later));
  const h = createHmac('sha1', key).update(step).digest();
  return String((h.readUInt32BE(h[19] & 15) & 0x7fffffff) % 1_000_000).padStart(6, '0');
}
