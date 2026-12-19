import react from '@vitejs/plugin-react'
import { defineConfig } from 'vite'

// https://vite.dev/config/
export default defineConfig({
  // Older targets rewrite light-dark() in a way that ignores the theme, which is chosen at run time.
  build: { cssTarget: ['chrome123', 'safari17.5'] },
  plugins: [react()],
})
