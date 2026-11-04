import '@ds/tokens/tokens.css';
import './app.css';
import { render } from 'solid-js/web';
import { applyMode, detectMode } from '@web/ui';
import { App } from './App';

const root = document.getElementById('root');
if (!root) throw new Error('The page has no #root element.');

const mode = applyMode(detectMode());
render(() => <App mode={mode} />, root);
