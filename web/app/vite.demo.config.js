// The public demo is a build of its own, from an entry of its own.
import { defineConfig } from 'vite';
import { fileURLToPath } from 'node:url';
const here = (path) => fileURLToPath(new URL(path, import.meta.url));
export default defineConfig({
  root: here('./demo'), publicDir: here('./public'), base: './',
  build: { outDir: here('./dist-demo'), emptyOutDir: true, license: { fileName: 'licenses.md' }, assetsInlineLimit: 0, sourcemap: false, target: 'es2022', modulePreload: { polyfill: false } },
});
