import { defineConfig } from 'vite'

import tailwindcss from '@tailwindcss/vite'
import viteReact from '@vitejs/plugin-react'

export default defineConfig({
  resolve: { tsconfigPaths: true },
  server: {
    // Dev only: the daemon serves the built app same-origin in production.
    proxy: { '/api': 'http://127.0.0.1:8666' },
  },
  plugins: [tailwindcss(), viteReact()],
})
