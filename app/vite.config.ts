import { svelte } from '@sveltejs/vite-plugin-svelte';
import { createHash } from 'node:crypto';
import { readdirSync, readFileSync, statSync, writeFileSync } from 'node:fs';
import { join, relative } from 'node:path';
import type { Plugin } from 'vite';
import { defineConfig } from 'vitest/config';

const used = new Set<string>();

/** Notes which packages end up in the app and in its workers: tools/licenses/collect.py needs their license texts. */
function bundledPackages(): Plugin {
  return {
    name: 'bundled-packages',
    apply: 'build',
    generateBundle() {
      for (const id of this.getModuleIds()) {
        // Code the bundler adds itself has no file.
        const own = /^\0(vite|rolldown)\//.exec(id);
        const folder = own ? `node_modules/${own[1]}` : /^\0?(.*\/node_modules\/(?:@[^/]+\/)?[^/]+)\//.exec(id)?.[1];
        if (folder) used.add(own ? folder : relative(import.meta.dirname, folder));
      }
    },
    writeBundle() {
      writeFileSync(join(import.meta.dirname, 'bundled-packages.json'), JSON.stringify([...used].toSorted(), null, 1));
    },
  };
}

const service = process.env.SERVICE ?? 'http://127.0.0.1:8090';

/** Writes sw.js with the list of everything the app consists of, so it opens without network. */
function serviceWorker(): Plugin {
  const files = (folder: string): string[] => readdirSync(folder).flatMap((name) => {
    const path = join(folder, name);
    return statSync(path).isDirectory() ? files(path) : [path];
  });
  return {
    name: 'service-worker',
    apply: 'build',
    enforce: 'post',
    generateBundle(_, bundle) {
      const own = files('public').map((path) => `/${relative('public', path).split('/').map(encodeURIComponent).join('/')}`);
      const list = [...Object.keys(bundle).filter((name) => !name.endsWith('.map')).map((name) => `/${name}`), ...own.filter((path) => !path.endsWith('.txt'))];
      if (!list.includes('/index.html')) list.push('/index.html');
      const template = readFileSync('src/offline/sw.js', 'utf8');
      const version = createHash('sha256').update(template + JSON.stringify(list.toSorted())).digest('hex').slice(0, 12);
      this.emitFile({ type: 'asset', fileName: 'sw.js', source: template.replace('__VERSION__', version).replace('__FILES__', JSON.stringify(list)) });
    },
  };
}

export default defineConfig({
  plugins: [svelte(), serviceWorker(), bundledPackages()],
  worker: { format: 'es', plugins: () => [bundledPackages()] },
  ...(process.env.VITEST && { resolve: { conditions: ['browser'] } }),
  // iOS 16.4 is the first version that can use a canvas in a worker
  build: { target: ['safari16.4', 'chrome111', 'firefox115'], chunkSizeWarningLimit: 1500 },
  server: { proxy: { '/data': service, '/api': service, '/l/': service } },
  test: { include: ['tests/unit/**/*.test.ts'] },
});
