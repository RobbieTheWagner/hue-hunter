import { dirname, resolve } from 'path';
import { fileURLToPath } from 'url';

import tailwindcss from '@tailwindcss/vite';
import { defineConfig } from 'vite';

const __dirname = dirname(fileURLToPath(import.meta.url));

// The plugin embeds these files by name, so they carry no content hash.
export default defineConfig({
  root: 'renderer',
  base: './',
  plugins: [tailwindcss()],
  clearScreen: false,
  build: {
    outDir: resolve(__dirname, 'tauri-plugin/magnifier'),
    emptyOutDir: true,
    modulePreload: false,
    rollupOptions: {
      output: {
        entryFileNames: 'magnifier.js',
        assetFileNames: 'magnifier.[ext]',
      },
    },
  },
});
