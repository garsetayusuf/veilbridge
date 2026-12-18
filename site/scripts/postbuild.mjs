import { copyFile } from 'node:fs/promises'

// Vercel serves 404.html for unknown paths on a static deployment.
await copyFile('dist/client/404/index.html', 'dist/client/404.html')
console.log('postbuild: wrote dist/client/404.html')
