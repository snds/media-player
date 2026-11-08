import '@ds/tokens/tokens.css';
import './app.css';
import { render } from 'solid-js/web';
import { browserEnv, probeBrowser } from '@web/capabilities';
import { chooseHlsMode, HlsAdapter } from '@web/player';
import { applyMode, detectMode } from '@web/ui';
import { App, type AppDeps } from './App';

const root = document.getElementById('root');
if (!root) throw new Error('The page has no #root element.');

const deps: AppDeps = {
  origin: window.location.origin,
  probe: async () => probeBrowser(await browserEnv()),
  createPlayer: (video) => {
    // Native HLS first in Safari, as browserEnv() decides: it plays Dolby Vision and AirPlay only that way.
    const mode = chooseHlsMode(video, 'MediaSource' in window, 'WebKitPlaybackTargetAvailabilityEvent' in window);
    if (!mode) throw new Error('This browser has no way of playing HLS.');
    return new HlsAdapter({ video, mode });
  },
};

const mode = applyMode(detectMode());
render(() => <App mode={mode} deps={deps} />, root);
