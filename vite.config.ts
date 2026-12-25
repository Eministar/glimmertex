import { cpSync } from 'node:fs';
import react from '@vitejs/plugin-react';
import { defineConfig } from 'vite';

// PDF.js braucht seine WASM-Decoder (JBIG2, JPEG 2000) als Dateien.
cpSync('node_modules/pdfjs-dist/wasm', 'public/pdfjs-wasm', { recursive: true });

export default defineConfig({
  plugins: [react()],
  clearScreen: false,
  server: { port: 1420, strictPort: true, watch: { ignored: ['**/src-tauri/**'] } },
  build: { target: ['es2022', 'safari15'], chunkSizeWarningLimit: 1500 },
});
