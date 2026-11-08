// WEB-072: the folder field's browser of the server's folders. It lists exactly what
// `GET /api/v1/admin/folders` returns, goes in and up, is one tab stop moved along with the arrow keys,
// Home and End, puts the chosen path in the field (which can still be typed in), and says plainly when the
// server refuses. The server is fakeFetch.
import { cleanup, fireEvent, render, screen, waitFor, within } from '@solidjs/testing-library';
import { createApiClient } from '@web/api';
import { afterEach, describe, expect, it } from 'vitest';
import { fakeFetch, json } from './fake-server';
import { FolderField } from './FolderField';

afterEach(cleanup);

const LISTS: Record<string, unknown> = {
  '': { folders: [{ name: '/srv/media', path: '/srv/media' }, { name: '/Volumes/Share', path: '/Volumes/Share' }], truncated: false },
  '/srv/media': {
    path: '/srv/media',
    folders: [
      { name: 'Films', path: '/srv/media/Films', library_id: 'lib_1' },
      { name: 'Kids', path: '/srv/media/Kids', library_id: 'lib_9' },
      { name: 'Shows', path: '/srv/media/Shows' },
    ],
    truncated: false,
  },
  '/srv/media/Shows': { path: '/srv/media/Shows', parent: '/srv/media', folders: [], truncated: true },
};

function setup(answer?: (path: string) => Response) {
  const server = fakeFetch({
    'GET /api/v1/admin/folders': (request) => {
      const path = new URL(request.url).searchParams.get('path') ?? '';
      if (answer) return answer(path);
      return json(200, LISTS[path] ?? { path, folders: [], truncated: false });
    },
  });
  const client = createApiClient({ baseUrl: 'http://127.0.0.1:8096', accessToken: () => 'tok', fetch: server.fetch });
  let typed = '';
  render(() => (
    <form onInput={(e) => (typed = (e.target as HTMLInputElement).value)}>
      <FolderField client={client} id="f" name="folder" hint="Type it, or browse." libraryName={(id) => (id === 'lib_1' ? 'Films' : undefined)} />
    </form>
  ));
  return { calls: server.calls, typed: () => typed };
}

const field = () => screen.getByLabelText('Folder on the server') as HTMLInputElement;
const browse = () => screen.getByRole('button', { name: /server's folders$/ });
const folderButtons = (place: string) => within(screen.getByRole('list', { name: `Folders in ${place}` })).getAllByRole('button');

describe('WEB-072: browsing the server for a folder', () => {
  it('reads nothing until asked, then lists the starting places the server gives, and only those', async () => {
    const t = setup();
    expect(t.calls).toEqual([]);
    expect(browse().getAttribute('aria-expanded')).toBe('false');
    fireEvent.click(browse());
    const buttons = await waitFor(() => folderButtons("The server's starting places"));
    expect(buttons.map((b) => b.textContent)).toEqual(['/srv/media', '/Volumes/Share']);
    expect(t.calls.map((c) => c.path)).toEqual(['/api/v1/admin/folders']);
    expect(browse().getAttribute('aria-expanded')).toBe('true');
    expect(browse().textContent).toBe("Close the server's folders");
    // Focus goes to the first folder; no Up and no Use at the starting places.
    expect(document.activeElement).toBe(buttons[0]);
    expect(screen.queryByRole('button', { name: /^Up to/ })).toBeNull();
    expect(screen.queryByRole('button', { name: /^Use / })).toBeNull();
  });

  it('opens a folder with Enter, says which ones another library has, and goes up again', async () => {
    const t = setup();
    fireEvent.click(browse());
    const [srv] = await waitFor(() => folderButtons("The server's starting places"));
    fireEvent.click(srv!);
    const inside = await waitFor(() => folderButtons('/srv/media'));
    expect(t.calls.at(-1)!.path).toBe('/api/v1/admin/folders?path=%2Fsrv%2Fmedia');
    expect(inside.map((b) => b.textContent)).toEqual(['Films', 'Kids', 'Shows']);
    // Read with the folder's name, from the server's library_id.
    const note = (b: HTMLElement) => document.getElementById(b.getAttribute('aria-describedby') ?? '')?.textContent;
    expect(note(inside[0]!)).toBe('Already in Films');
    expect(note(inside[1]!)).toBe('Already in a library');
    expect(inside[2]!.getAttribute('aria-describedby')).toBeNull();
    expect(document.activeElement).toBe(inside[0]);
    // The starting place has no parent: Up goes back to the starting places.
    fireEvent.click(screen.getByRole('button', { name: 'Up to the starting places' }));
    await waitFor(() => folderButtons("The server's starting places"));
    expect(t.calls.at(-1)!.path).toBe('/api/v1/admin/folders');
  });

  it('is one tab stop, moved along with the arrow keys, Home and End', async () => {
    setup();
    fireEvent.click(browse());
    fireEvent.click((await waitFor(() => folderButtons("The server's starting places")))[0]!);
    const buttons = await waitFor(() => folderButtons('/srv/media'));
    const tabStops = () => buttons.filter((b) => b.tabIndex === 0);
    expect(tabStops()).toEqual([buttons[0]]);
    fireEvent.keyDown(buttons[0]!, { key: 'ArrowDown' });
    expect(document.activeElement).toBe(buttons[1]);
    expect(tabStops()).toEqual([buttons[1]]);
    fireEvent.keyDown(buttons[1]!, { key: 'End' });
    expect(document.activeElement).toBe(buttons[2]);
    fireEvent.keyDown(buttons[2]!, { key: 'ArrowDown' });
    expect(document.activeElement).toBe(buttons[2]);
    fireEvent.keyDown(buttons[2]!, { key: 'Home' });
    expect(document.activeElement).toBe(buttons[0]);
    fireEvent.keyDown(buttons[0]!, { key: 'ArrowUp' });
    expect(document.activeElement).toBe(buttons[0]);
    expect(tabStops()).toEqual([buttons[0]]);
  });

  it('Use this folder puts its path in the field, as if typed, closes the browser and goes back to the field', async () => {
    const t = setup();
    fireEvent.click(browse());
    fireEvent.click((await waitFor(() => folderButtons("The server's starting places")))[0]!);
    fireEvent.click((await waitFor(() => folderButtons('/srv/media')))[2]!);
    await screen.findByRole('button', { name: 'Up to /srv/media' });
    // An empty folder says so, and a list the server cut short says to type the path.
    expect(screen.getByText('No folders in here.')).toBeTruthy();
    expect(screen.getByText(/only the first are listed\. Type the path instead\./)).toBeTruthy();
    expect(document.activeElement?.textContent).toBe('/srv/media/Shows');
    fireEvent.click(screen.getByRole('button', { name: 'Use /srv/media/Shows' }));
    expect(field().value).toBe('/srv/media/Shows');
    expect(t.typed()).toBe('/srv/media/Shows');
    expect(document.activeElement).toBe(field());
    expect(browse().getAttribute('aria-expanded')).toBe('false');
    expect(screen.getByRole('status').textContent).toBe('Chose /srv/media/Shows.');
  });

  it('typing a path stays possible, with the browser closed or open', async () => {
    setup();
    fireEvent.input(field(), { target: { value: '/mnt/typed' } });
    fireEvent.click(browse());
    await waitFor(() => folderButtons("The server's starting places"));
    expect(field().value).toBe('/mnt/typed');
    expect(field().disabled).toBe(false);
  });

  it('says plainly when the server refuses a folder outside its starting places', async () => {
    setup((path) =>
      path === ''
        ? json(200, LISTS[''])
        : json(400, {
            type: 'urn:x',
            title: 'A field is invalid.',
            status: 400,
            code: 'REQUEST.INVALID',
            retryable: false,
            correlation_id: 'req_1',
            errors: [{ field: 'path', code: 'REQUEST.NOT_ALLOWED' }],
          }),
    );
    fireEvent.click(browse());
    fireEvent.click((await waitFor(() => folderButtons("The server's starting places")))[1]!);
    const alert = await screen.findByRole('alert');
    expect(alert.textContent).toBe("The server only shows folders inside the places it's set to share. Type the path instead, or go back to the starting places.");
  });
});
