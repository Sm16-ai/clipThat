import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { defineConfig } from 'vite';
import react from '@vitejs/plugin-react';

function resolveApiTarget(): string {
  if (process.env.VITE_API_TARGET) {
    return process.env.VITE_API_TARGET;
  }
  try {
    const configDir = path.dirname(fileURLToPath(import.meta.url));
    const envContent = fs.readFileSync(path.resolve(configDir, '../../.env'), 'utf8');
    const match = envContent.match(/^\s*PORT\s*=\s*(\d+)\s*$/m);
    if (match?.[1]) {
      return `http://127.0.0.1:${match[1]}`;
    }
  } catch {
    // Fallback to default port if root .env is absent
  }
  return 'http://127.0.0.1:8080';
}

const apiTarget = resolveApiTarget();

export default defineConfig({
  plugins: [react()],
  server: {
    port: 5173,
    strictPort: true,
    proxy: {
      '/api': {
        target: apiTarget,
        changeOrigin: true,
      },
      '/s/': {
        target: apiTarget,
        changeOrigin: true,
      },
    },
  },
  build: {
    outDir: 'dist',
    emptyOutDir: true,
  },
});
