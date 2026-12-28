import { svelte } from '@sveltejs/vite-plugin-svelte';
import { defineConfig } from 'vitest/config';

const service = process.env.SERVICE ?? 'http://127.0.0.1:8090';

export default defineConfig({
  plugins: [svelte()],
  worker: { format: 'es' },
  ...(process.env.VITEST && { resolve: { conditions: ['browser'] } }),
  // iOS 16.4 is the first version that can use a canvas in a worker
  build: { target: ['safari16.4', 'chrome111', 'firefox115'], chunkSizeWarningLimit: 1500 },
  server: { proxy: { '/data': service, '/api': service, '/l/': service } },
  test: { include: ['tests/unit/**/*.test.ts'] },
});
