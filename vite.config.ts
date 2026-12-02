import { defineConfig } from 'vitest/config'
import react from '@vitejs/plugin-react'
import tailwindcss from '@tailwindcss/vite'
import { fileURLToPath, URL } from 'node:url'

// https://tauri.app/start/frontend/vite/
const web = (file: string) => fileURLToPath(new URL(`./src/web/${file}`, import.meta.url))

export default defineConfig(({ mode }) => ({
  plugins: [react(), tailwindcss()],
  // The web version uses relative asset addresses so it works at any mount path (e.g. /pll/label-layout/).
  base: mode === 'web' ? './' : '/',
  // `--mode web` swaps the desktop shell's APIs for HTTP ones (served by crates/web-server).
  resolve: mode === 'web' ? { alias: {
    '@tauri-apps/api/core': web('core.ts'), '@tauri-apps/api/webview': web('webview.ts'),
    '@tauri-apps/api/path': web('path.ts'), '@tauri-apps/plugin-dialog': web('dialog.ts'),
  } } : {},
  clearScreen: false,
  server: { port: 1420, strictPort: true, watch: { ignored: ['**/src-tauri/**', '**/crates/**', '**/target/**'] } },
  test: { environment: 'jsdom', include: ['src/**/*.test.{ts,tsx}'] },
  envPrefix: ['VITE_', 'TAURI_ENV_*'],
  build: {
    target: process.env.TAURI_ENV_PLATFORM === 'windows' ? 'chrome105' : 'safari14',
    minify: !process.env.TAURI_ENV_DEBUG ? 'esbuild' : false,
    sourcemap: !!process.env.TAURI_ENV_DEBUG,
    chunkSizeWarningLimit: 2000,
  },
}))
