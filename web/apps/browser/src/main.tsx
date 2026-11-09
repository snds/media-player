// DS-005: Warm Cinema's tokens, and its fonts from our own server (fetched only when text needs them).
import '@web/tokens/tokens.css';
import '@web/tokens/fonts.css';
import './app.css';
import { render } from 'solid-js/web';
import { openCache } from '@web/data';
import { chooseHlsMode, HlsAdapter } from '@web/player';
import { applyMode, detectMode, themeKeeper } from '@web/ui';
import { App, type AppDeps } from './App';
import { linkLanding } from './device-code';
import type { SocketLike } from './live-channel';
import { BROADCAST_NAME, type BroadcastLike } from './live-tabs';

const root = document.getElementById('root');
if (!root) throw new Error('The page has no #root element.');

/** Some private windows and locked-down browsers refuse storage; then there is nothing old to delete. */
function sessionStorageOrNothing(): Storage | undefined {
  try {
    return window.sessionStorage;
  } catch {
    return undefined;
  }
}

/** The same for localStorage, where only the last profile chosen is kept (WEB-036). */
function localStorageOrNothing(): Storage | undefined {
  try {
    return window.localStorage;
  } catch {
    return undefined;
  }
}

const deps: AppDeps = {
  origin: window.location.origin,
  // Opened at the address a TV shows (WEB-039): the pairing page first, with `?code=` in its field.
  link: linkLanding(window.location.pathname, window.location.search),
  leftLink: () => window.history.replaceState(null, '', '/'),
  // Opened at once, so it's ready by the time sign-in finishes.
  cache: openCache(),
  // Only so a refresh token the old stopgap saved here is deleted. The sign-in is an HttpOnly cookie now.
  storage: sessionStorageOrNothing(),
  // The last profile chosen here: IDs and the sign-in name, never a token or a password.
  memory: localStorageOrNothing(),
  locks: 'locks' in navigator ? navigator.locks : undefined,
  // Live updates (WEB-012): one WebSocket per device, shared between this site's tabs.
  live: {
    openSocket: (url) => new WebSocket(url) as unknown as SocketLike,
    broadcast: () => ('BroadcastChannel' in window ? (new BroadcastChannel(BROADCAST_NAME) as unknown as BroadcastLike) : undefined),
    onWake: (fn) => {
      const onVisible = () => {
        if (document.visibilityState === 'visible') fn();
      };
      window.addEventListener('online', fn);
      document.addEventListener('visibilitychange', onVisible);
      return () => {
        window.removeEventListener('online', fn);
        document.removeEventListener('visibilitychange', onVisible);
      };
    },
  },
  // Loaded on the first Play, not in the first download (WEB-007). HlsAdapter loads it the same way.
  probe: async () => {
    const { browserEnv, probeBrowser } = await import('@web/capabilities');
    return probeBrowser(await browserEnv());
  },
  createPlayer: (video) => {
    // Native HLS first in Safari, as browserEnv() decides: it plays Dolby Vision and AirPlay only that way.
    const mode = chooseHlsMode(video, 'MediaSource' in window, 'WebKitPlaybackTargetAvailabilityEvent' in window);
    if (!mode) throw new Error('This browser has no way of playing HLS.');
    return new HlsAdapter({ video, mode });
  },
};

const mode = applyMode(detectMode());
// DS-005: Automatic until a profile's own choice is read; then that, following the system when it's Automatic.
const theme = themeKeeper(mode.form);
render(() => <App mode={mode} deps={deps} theme={theme} />, root);
