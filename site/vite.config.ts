import { defineConfig } from 'vite'

import { tanstackStart } from '@tanstack/react-start/plugin/vite'

import tailwindcss from '@tailwindcss/vite'
import viteReact from '@vitejs/plugin-react'

const config = defineConfig({
  resolve: { tsconfigPaths: true },
  // Prerender fetches the preview server over 127.0.0.1; pin the bind host so
  // it does not end up on ::1 where localhost resolves to IPv6 first.
  preview: { host: '127.0.0.1' },
  plugins: [
    tanstackStart({
      prerender: { enabled: true },
    }),
    tailwindcss(),
    viteReact(),
  ],
})

export default config
