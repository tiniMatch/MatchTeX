import { cpSync } from 'node:fs'
import { join } from 'node:path'
import { defineConfig } from 'vite'
import vue from '@vitejs/plugin-vue'

export default defineConfig({
  plugins: [
    vue(),
    {
      name: 'pdfjs-data',
      apply: 'build',
      writeBundle({ dir }) {
        // PDF.js requests individual character maps by name at render time.
        for (const folder of ['cmaps', 'standard_fonts']) {
          cpSync(join('node_modules/pdfjs-dist', folder), join(dir!, 'pdfjs', folder), { recursive: true })
        }
      },
    },
  ],
  server: {
    host: '127.0.0.1',
    port: 5175,
    strictPort: true,
    proxy: {
      '/api': {
        target: 'http://127.0.0.1:8090',
        changeOrigin: true,
      },
      '/ws': {
        target: 'ws://127.0.0.1:8090',
        changeOrigin: true,
        ws: true,
      },
    },
  },
  build: {
    outDir: 'dist',
    sourcemap: false,
    // Browser-only inspection of a draft before the author accepts it.
    // Rollup shares the actual editor modules, including their cache hashes.
    rollupOptions: {
      input: { index: 'index.html', inspect: 'src/editor/inspect.ts' },
      preserveEntrySignatures: 'exports-only',
      output: { entryFileNames: entry => entry.name === 'inspect' ? 'inspect.js' : 'assets/[name]-[hash].js' },
    },
    chunkSizeWarningLimit: 1200,
  },
})
