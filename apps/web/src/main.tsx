import './app/carryOver';
import '@fontsource-variable/bricolage-grotesque/standard.css';
import '@fontsource/be-vietnam-pro/400.css';
import '@fontsource/be-vietnam-pro/500.css';
import '@fontsource/be-vietnam-pro/600.css';
import './design/tokens.css';

import { StrictMode } from 'react';
import { createRoot } from 'react-dom/client';
import { loadServerOptions } from './account/serverOptions';
import { useAccount } from './account/store';
import { App } from './app/App';
import { watchInstallability } from './app/install';
import { registerServiceWorker } from './app/pwa';
import { ErrorBoundary } from './design/ErrorBoundary';
import { initMotion } from './design/motion';
import { initTheme } from './design/theme';
import { initWallpaper } from './design/wallpaperStore';
import { useDownloads } from './downloads/store';
import { startEqualizer } from './player/equalizerStore';
import { useRooms } from './rooms/store';

// Neither blocks the first paint: the app is usable signed out and without a worker.
// A room is re-entered only once the session that belongs to it is back.
void useAccount
  .getState()
  .restore()
  .then(() => useRooms.getState().resume());
void useDownloads.getState().init();
void loadServerOptions();
registerServiceWorker();
watchInstallability();
initTheme();
initMotion();
initWallpaper();
startEqualizer();

const root = document.getElementById('root');
if (!root) throw new Error('Missing #root element');

createRoot(root).render(
  <StrictMode>
    <ErrorBoundary area="ứng dụng">
      <App />
    </ErrorBoundary>
  </StrictMode>,
);
