import { fileURLToPath } from 'node:url';
import tailwindcss from '@tailwindcss/vite';
import react from '@vitejs/plugin-react';
import { VitePWA } from 'vite-plugin-pwa';
import { defineConfig } from 'vitest/config';

// The Rust front door. It answers what it owns and forwards the rest to Express (4001).
const backend = `http://127.0.0.1:${process.env.MUSIFY_BACKEND_PORT ?? '4000'}`;

const DAY = 24 * 60 * 60;

// Where the site is served from: '/' locally and on the server, '/Musify/' on GitHub Pages.
const base = process.env.VITE_BASE ?? '/';

export default defineConfig({
  base,
  plugins: [
    react(),
    tailwindcss(),
    VitePWA({
      // `prompt`: a new build waits until src/app/pwa.ts decides it is safe to
      // reload, so an update never cuts off a song.
      registerType: 'prompt',
      injectRegister: false,
      includeAssets: ['favicon.png', 'icon.svg', 'apple-touch-icon.png'],
      manifest: {
        id: base,
        name: 'Musify',
        short_name: 'Musify',
        description: 'Nghe nhạc với lời bài hát đồng bộ, bảng xếp hạng và thư viện của riêng bạn.',
        lang: 'vi',
        start_url: base,
        scope: base,
        display: 'standalone',
        orientation: 'portrait',
        theme_color: '#07080b',
        background_color: '#07080b',
        icons: [
          { src: 'icon-192.png', sizes: '192x192', type: 'image/png', purpose: 'any' },
          { src: 'icon-512.png', sizes: '512x512', type: 'image/png', purpose: 'any' },
          { src: 'icon-512.png', sizes: '512x512', type: 'image/png', purpose: 'maskable' },
        ],
      },
      workbox: {
        cleanupOutdatedCaches: true,
        globPatterns: ['**/*.{js,css,html,png,webp,woff2}'],
        // The legacy .woff fallbacks are only for browsers that cannot run this app anyway.
        // Full-size wallpapers are fetched when someone picks one, not with every install.
        globIgnores: ['**/*.woff', '**/wallpaper-*.webp'],
        // The API, audio streams and the rooms socket must always reach the network.
        navigateFallbackDenylist: [/^\/api\//, /^\/ws\//],
        runtimeCaching: [
          {
            // Artwork: immutable per URL, so serve from cache and keep a bounded set.
            urlPattern:
              /^https:\/\/(i\.ytimg\.com|[^/]*\.googleusercontent\.com|[^/]*\.ggpht\.com)\//,
            handler: 'CacheFirst',
            options: {
              cacheName: 'musify-artwork',
              expiration: { maxEntries: 600, maxAgeSeconds: 30 * DAY },
              cacheableResponse: { statuses: [0, 200] },
            },
          },
          {
            // A wallpaper once shown keeps working offline. File names carry a hash.
            urlPattern: /\/assets\/wallpaper-[^/]+\.webp$/,
            handler: 'CacheFirst',
            options: {
              cacheName: 'musify-wallpapers',
              expiration: { maxEntries: 8 },
              cacheableResponse: { statuses: [200] },
            },
          },
        ],
      },
      // No service worker in development: it would cache modules and hide changes.
      devOptions: { enabled: false },
    }),
  ],
  resolve: {
    alias: { '@': fileURLToPath(new URL('./src', import.meta.url)) },
  },
  build: {
    rolldownOptions: {
      output: {
        // Libraries change far less often than the app, so they get their own
        // long-lived files instead of being re-downloaded with every release.
        codeSplitting: {
          groups: [
            {
              name: 'react',
              test: /node_modules[\\/](react|react-dom|scheduler|react-router)[\\/]/,
            },
            {
              name: 'motion',
              test: /node_modules[\\/](motion|framer-motion|motion-dom|motion-utils)[\\/]/,
            },
            { name: 'query', test: /node_modules[\\/]@tanstack[\\/]/ },
          ],
        },
      },
    },
  },
  server: {
    host: '127.0.0.1',
    port: 3100,
    strictPort: true,
    proxy: {
      '/api': { target: backend, changeOrigin: true },
      '/ws': { target: backend, ws: true, changeOrigin: true },
    },
  },
  test: {
    environment: 'node',
    include: ['src/**/*.test.ts'],
  },
});
