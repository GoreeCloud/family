import { defineConfig } from 'vite';
export default defineConfig({
  base: './',
  build: { license: { fileName: 'licenses.md' }, assetsInlineLimit: 0, sourcemap: false, target: 'es2022', modulePreload: { polyfill: false } },
});
