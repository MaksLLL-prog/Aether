import { defineConfig } from 'vite';
import { svelte } from '@sveltejs/vite-plugin-svelte';
import { fileURLToPath } from 'node:url';

const page = (name: string) => fileURLToPath(new URL(`./${name}.html`, import.meta.url));

export default defineConfig({
  plugins: [svelte()],
  clearScreen: false,
  server: { port: 1420, strictPort: true, host: 'localhost' },
  build: {
    target: 'es2022',
    minify: 'esbuild',
    // основной интерфейс + внутренние страницы aether://…
    rollupOptions: {
      input: {
        index: page('index'),
        history: page('history'),
        bookmarks: page('bookmarks'),
        downloads: page('downloads'),
      },
    },
  },
});
