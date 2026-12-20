import { copyFile } from 'node:fs/promises'

// Vercel serves 404.html for unknown paths on a static deployment.
try {
  await copyFile('dist/client/404/index.html', 'dist/client/404.html')
  console.log('postbuild: wrote dist/client/404.html')
} catch {
  console.warn('postbuild: dist/client/404/index.html was not emitted; skipping 404.html')
}

// The installer is served from the site too, so `curl -fsSL https://<site>/install.sh | sh`
// runs the same script as the repository (Vercel checks out the whole repo even when the
// site is the root directory).
try {
  await copyFile('../install.sh', 'dist/client/install.sh')
  console.log('postbuild: wrote dist/client/install.sh')
} catch {
  console.warn('postbuild: ../install.sh not found; skipping install.sh')
}
