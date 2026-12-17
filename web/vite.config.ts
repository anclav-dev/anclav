import { fileURLToPath } from 'node:url'
import { defineConfig } from 'vite'
import react from '@vitejs/plugin-react'
import tailwindcss from '@tailwindcss/vite'

// The desktop app (apps/desktop) loads `dist/` in release builds and this dev
// server (`devUrl` in tauri.conf.json) under `tauri dev`: `index.html` in its
// main window, `browser.html` in each profile's browser window, `terminal.html` in
// each profile's terminal window, `tray.html` in the menu bar window, `processes.html`
// in each profile's process window. Tailwind has no
// config file: the theme lives in CSS (`src/styles/theme.css`).
export default defineConfig({
  plugins: [react(), tailwindcss()],
  resolve: {
    alias: [{ find: '~', replacement: fileURLToPath(new URL('./src', import.meta.url)) }],
  },
  // `tauri dev` prints its own output into the same terminal; keep it.
  clearScreen: false,
  build: {
    outDir: 'dist',
    emptyOutDir: true,
    sourcemap: false,
    target: 'es2022',
    rolldownOptions: {
      input: {
        main: fileURLToPath(new URL('./index.html', import.meta.url)),
        browser: fileURLToPath(new URL('./browser.html', import.meta.url)),
        terminal: fileURLToPath(new URL('./terminal.html', import.meta.url)),
        tray: fileURLToPath(new URL('./tray.html', import.meta.url)),
        processes: fileURLToPath(new URL('./processes.html', import.meta.url)),
      },
    },
  },
  server: {
    port: 5173,
    // The desktop app expects exactly this port (devUrl).
    strictPort: true,
  },
})
