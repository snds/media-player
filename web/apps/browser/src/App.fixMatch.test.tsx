// WEB-080 in the app: Fix match on an item's details page. Only a sign-in the server lets manage libraries is
// offered it. Three actions fix a mismatch: find the right item (the server's suggestions, or a typed search),
// preview (each item's title, year, IDs, files and watch history, before and after, and which files move),
// apply. A split asks which item keeps the watch history; a 409 is said beside the button it refused; after
// applying, `library.items_changed` (and the app's own ask) reads the page again, with focus kept on Fix match.
// The server is fakeFetch; the channel is a FakeSocket the test speaks for.
import { cleanup, fireEvent, render, screen, waitFor, within } from '@solidjs/testing-library';
import userEvent from '@testing-library/user-event';
import { afterEach, describe, expect, it } from 'vitest';
import type { DeviceCaps } from '@web/capabilities';
import { FakeAdapter, type PlayerAdapter } from '@web/player';
import { App, type AppDeps } from './App';
import { fakeSockets, itemsChanged, ready } from './fake-live';
import { clip, cookieServer, detail, discovery, films, item, json, problem, profile, rails, session } from './fake-server';
import type { FixMatchResult, MatchCandidateList } from './fix-match';

afterEach(cleanup);

const ORIGIN = 'http://127.0.0.1:8096';
const ADMIN = ['browse_libraries', 'manage_libraries'];

// Two films joined as one: the same file name in two folders, whose NFO files name different films.
const joined = item({ title: 'Harbor Light', sort_title: 'harbor light', year: 2001 });
const fileA = { ...clip, id: 'file_a', item_id: 'itm_1', relative_path: 'a/Harbor Light (2001).mkv' };
const fileB = { ...clip, id: 'file_b', item_id: 'itm_1', relative_path: 'b/Harbor Light (2001).mkv' };
const night = item({ id: 'itm_2', title: 'Harbor Night', sort_title: 'harbor night', year: 2003 });

const facts = (title: string, year: number, fileIds: string[], history: number, locked: string[] = []) => ({
  title,
  year,
  external_ids: [],
  locked_fields: locked,
  file_ids: fileIds,
  watch_history_profiles: history,
});

const splitPreview: FixMatchResult = {
  applied: false,
  read_again: true,
  items: [
    { id: 'itm_1', kind: 'movie', outcome: 'updated', before: facts('Harbor Light', 2001, ['file_a', 'file_b'], 2), after: facts('Harbor Light', 2001, ['file_a'], 2) },
    { kind: 'movie', outcome: 'created', after: facts('Harbor Night', 2003, ['file_b'], 0, ['title', 'year']) },
  ],
  moved_files: [{ file_id: 'file_b', relative_path: fileB.relative_path, from_item_id: 'itm_1' }],
};

const movePreview: FixMatchResult = {
  applied: false,
  read_again: true,
  items: [
    { id: 'itm_1', kind: 'movie', outcome: 'updated', before: facts('Harbor Light', 2001, ['file_a', 'file_b'], 0), after: facts('Harbor Light', 2001, ['file_a'], 0) },
    { id: 'itm_2', kind: 'movie', outcome: 'updated', before: facts('Harbor Night', 2003, ['file_c'], 1), after: facts('Harbor Night', 2003, ['file_c', 'file_b'], 1, ['title', 'year']) },
  ],
  moved_files: [{ file_id: 'file_b', relative_path: fileB.relative_path, from_item_id: 'itm_1', to_item_id: 'itm_2' }],
};

const candidates = (list = [{ item: night, reasons: ['title_words' as const], title_score_pct: 60, file_count: 1 }]): MatchCandidateList => ({
  searched: { title: 'Harbor Light', year: 2001, external_ids: [] },
  candidates: list,
});

type Handler = (request: Request, body: unknown) => Response;

function setup(permissions: string[] = ADMIN) {
  const state: {
    detail: ReturnType<typeof detail>;
    candidates: Handler;
    preview: Handler;
    apply: Handler;
  } = {
    detail: detail(joined, [fileA, fileB]),
    candidates: () => json(200, candidates()),
    preview: () => json(200, splitPreview),
    apply: () => json(200, { ...splitPreview, applied: true, scan_job_id: 'job_1' }),
  };
  let tickets = 0;
  const server = cookieServer({
    'GET /.well-known/server': () => json(200, discovery),
    'GET /api/v1/auth/session': () => json(200, { ...session(), permissions }),
    'GET /api/v1/users/usr_1/profiles': () => json(200, { items: [profile()], next_cursor: null }),
    'GET /api/v1/libraries': () => json(200, { items: [films], next_cursor: null }),
    'GET /api/v1/home': () => json(200, rails({ recently_added: [joined] })),
    'GET /api/v1/libraries/lib_1/items': () => json(200, { items: [joined], next_cursor: null }),
    'GET /api/v1/items/itm_1': () => json(200, state.detail),
    'GET /api/v1/items/itm_2': () => json(200, detail(night, [{ ...fileB, item_id: 'itm_2' }])),
    'GET /api/v1/items/itm_1/match-candidates': (request, body) => state.candidates(request, body),
    'POST /api/v1/items/itm_1/fix-match/preview': (request, body) => state.preview(request, body),
    'POST /api/v1/items/itm_1/fix-match': (request, body) => state.apply(request, body),
    'POST /api/v1/events/tickets': () => {
      const n = ++tickets;
      return json(201, { ticket: `mpe_${n}`, expires_at_ms: 1, url: `/api/v1/events?ticket=mpe_${n}` });
    },
  });
  const sockets = fakeSockets();
  const deps: AppDeps = {
    origin: ORIGIN,
    fetch: server.fetch,
    probe: async () => ({}) as DeviceCaps,
    createPlayer: () => new FakeAdapter({ durationMs: 6000 }) as PlayerAdapter,
    sleep: async () => {},
    live: { openSocket: sockets.open, random: () => 0 },
  };
  render(() => <App mode={{ form: 'desktop', theme: 'cinema', motion: 'full' }} deps={deps} />);
  return { state, calls: server.calls, sockets };
}

async function openDetails(t: ReturnType<typeof setup>) {
  fireEvent.input(await screen.findByLabelText('Username'), { target: { value: 'owner' } });
  fireEvent.input(screen.getByLabelText('Password'), { target: { value: 'a passphrase' } });
  fireEvent.click(screen.getByRole('button', { name: 'Sign in' }));
  await waitFor(() => expect(t.sockets.opened).toHaveLength(1));
  t.sockets.last().send(ready());
  fireEvent.click(await screen.findByRole('button', { name: 'Films' }));
  fireEvent.click(within(await screen.findByRole('list', { name: 'Films' })).getByRole('button', { name: /^Harbor Light, film/ }));
  await screen.findByRole('heading', { level: 1, name: 'Harbor Light' });
  await waitFor(() => expect(screen.queryByRole('status')).toBeNull());
}

async function openFix() {
  fireEvent.click(screen.getByRole('button', { name: 'Fix match' }));
  return screen.findByRole('dialog', { name: 'Fix the match for Harbor Light (2001)' });
}

/** The text of the elements that describe an element, as a screen reader reads them. */
const description = (el: Element) =>
  (el.getAttribute('aria-describedby') ?? '')
    .split(' ')
    .map((id) => document.getElementById(id)?.textContent ?? '')
    .join(' | ');

/** A row of a before-and-after table, by the words its header starts with, as a screen reader reads it. */
const row = (table: HTMLElement, header: string) => {
  const found = within(table)
    .getAllByRole('row')
    .find((r) => r.querySelector('th[scope="row"]')?.textContent?.startsWith(header));
  if (!found) throw new Error(`No row ${header}`);
  return found;
};

const posts = (calls: { method: string; path: string; body: unknown }[], path: string) => calls.filter((c) => c.method === 'POST' && c.path === path);
const PREVIEW = '/api/v1/items/itm_1/fix-match/preview';
const APPLY = '/api/v1/items/itm_1/fix-match';

describe('WEB-080: Fix match', () => {
  it('is offered only to an account that may manage libraries', async () => {
    const t = setup(['browse_libraries']);
    await openDetails(t);
    expect(screen.queryByRole('button', { name: 'Fix match' })).toBeNull();
    expect(screen.queryByRole('heading', { name: 'Wrong match?' })).toBeNull();
    expect(t.calls.some((c) => c.path.includes('match-candidates'))).toBe(false);
  });

  it('splits two films joined as one in three actions: find, preview, apply, asking who keeps the history', async () => {
    const t = setup();
    await openDetails(t);
    const dialog = await openFix();
    // The suggestions for the item itself, then for the ticked file's own name.
    await waitFor(() => expect(t.calls.some((c) => c.path === '/api/v1/items/itm_1/match-candidates')).toBe(true));
    const files = within(dialog).getByRole('group', { name: 'Which files are wrong?' });
    fireEvent.click(within(files).getByRole('checkbox', { name: 'b/Harbor Light (2001).mkv' }));
    await waitFor(() => expect(t.calls.some((c) => c.path === '/api/v1/items/itm_1/match-candidates?file_id=file_b')).toBe(true));
    t.state.candidates = () => json(200, candidates([]));

    // 1. Find: none of the suggestions, so the ticked file becomes a film of its own.
    fireEvent.click(within(dialog).getByRole('radio', { name: 'None of these: make the ticked files a film of their own' }));
    // Asked, in plain words, which keeps the watch history; nothing is chosen for the person.
    const history = within(dialog).getByRole('group', { name: 'Which one keeps the watch history?' });
    expect(description(history)).toMatch(/can’t tell which file was watched/);
    const stays = within(history).getByRole('radio', { name: 'Harbor Light (2001), with the files left here' });
    expect((stays as HTMLInputElement).checked).toBe(false);
    // Previewing without choosing says so beside the choice, with focus there.
    fireEvent.click(within(dialog).getByRole('button', { name: 'Preview' }));
    await waitFor(() => expect(description(history)).toMatch(/Choose which one keeps the watch history/));
    expect(document.activeElement).toBe(stays);
    expect(posts(t.calls, PREVIEW)).toHaveLength(0);
    fireEvent.click(stays);
    fireEvent.input(within(dialog).getByLabelText('Title'), { target: { value: 'Harbor Night' } });
    fireEvent.input(within(dialog).getByLabelText('Year'), { target: { value: '2003' } });

    // 2. Preview: nothing changes yet; each item before and after, and the file that moves.
    fireEvent.click(within(dialog).getByRole('button', { name: 'Preview' }));
    const heading = await within(dialog).findByRole('heading', { name: 'Check what changes. Nothing has changed yet.' });
    expect(document.activeElement).toBe(heading);
    expect(posts(t.calls, PREVIEW).map((c) => c.body)).toEqual([{ action: 'split', file_ids: ['file_b'], watch_history: 'stays', title: 'Harbor Night', year: 2003 }]);
    expect(posts(t.calls, APPLY)).toHaveLength(0);
    const thisOne = within(dialog).getByRole('table', { name: 'Harbor Light (2001): this film, changed' });
    const filesRow = row(thisOne, 'Files (changes)');
    expect(within(filesRow).getAllByRole('cell').map((c) => c.textContent)).toEqual(['Harbor Light (2001).mkv, Harbor Light (2001).mkv', 'Harbor Light (2001).mkv']);
    expect(row(thisOne, 'Watch history').textContent).toContain('2 profiles have watch history');
    const fresh = within(dialog).getByRole('table', { name: 'Harbor Night (2003): a new film' });
    expect(row(fresh, 'Title (changes)').textContent).toContain('Doesn’t exist yet');
    expect(row(fresh, 'Watch history').textContent).toContain('No watch history');
    expect(row(fresh, 'Locked against scans').textContent).toContain('title, year');
    expect(within(dialog).getByRole('heading', { name: 'Files that move' })).toBeTruthy();
    expect(dialog.textContent).toContain('Harbor Light (2001).mkv moves from Harbor Light (2001) to the new film, Harbor Night (2003).');
    expect(dialog.textContent).toContain('Set by hand and locked: title “Harbor Night”, year 2003.');
    expect(dialog.textContent).toMatch(/the server reads these files again/);

    // 3. Apply: the same request; the page is read again and focus stays on Fix match.
    const readsBefore = t.calls.filter((c) => c.path === '/api/v1/items/itm_1').length;
    t.state.detail = detail(joined, [fileA]);
    fireEvent.click(within(dialog).getByRole('button', { name: 'Apply' }));
    await waitFor(() => expect(screen.queryByRole('dialog')).toBeNull());
    expect(posts(t.calls, APPLY).map((c) => c.body)).toEqual([posts(t.calls, PREVIEW)[0]!.body]);
    await waitFor(() => expect(document.activeElement).toBe(screen.getByRole('button', { name: 'Fix match' })));
    expect(screen.getByRole('status').textContent).toBe('Done. 1 file changed item: Harbor Light (2001).mkv. The server is reading the files again, so titles may still change.');
    t.sockets.last().send(itemsChanged('lib_1', [{ id: 'itm_1', change: 'updated' }, { id: 'itm_3' }]));
    // One version left on the page, read once: the event and the app's own ask are gathered into one read.
    await waitFor(() => expect(screen.getByRole('group', { name: 'Version' })).toBeTruthy());
    await new Promise((resolve) => setTimeout(resolve, 400));
    expect(t.calls.filter((c) => c.path === '/api/v1/items/itm_1').length).toBe(readsBefore + 1);
    expect(document.activeElement).toBe(screen.getByRole('button', { name: 'Fix match' }));
  });

  it('moves a file to the item a suggestion names, and Back keeps the choices', async () => {
    const t = setup();
    t.state.preview = () => json(200, movePreview);
    t.state.apply = () => json(200, { ...movePreview, applied: true });
    await openDetails(t);
    const dialog = await openFix();
    fireEvent.click(within(dialog).getByRole('checkbox', { name: 'b/Harbor Light (2001).mkv' }));
    const target = await within(dialog).findByRole('radio', { name: 'Move the ticked files to Harbor Night (2003)' });
    expect(description(target)).toBe('Film · 1 file · Listed because: title fits');
    fireEvent.click(target);
    // Nothing set by hand is asked for a move.
    expect(within(dialog).queryByLabelText('Title')).toBeNull();
    fireEvent.click(within(dialog).getByRole('button', { name: 'Preview' }));
    await within(dialog).findByRole('heading', { name: /Nothing has changed yet/ });
    expect(posts(t.calls, PREVIEW).map((c) => c.body)).toEqual([{ action: 'move', file_ids: ['file_b'], target_item_id: 'itm_2' }]);
    expect(dialog.textContent).toContain('Harbor Light (2001).mkv moves from Harbor Light (2001) to Harbor Night (2003).');
    const other = within(dialog).getByRole('table', { name: 'Harbor Night (2003): changed' });
    expect(row(other, 'Files (changes)').textContent).toContain('1 file');
    fireEvent.click(within(dialog).getByRole('button', { name: 'Back' }));
    expect(document.activeElement).toBe(within(dialog).getByRole('button', { name: 'Preview' }));
    expect((within(dialog).getByRole('radio', { name: 'Move the ticked files to Harbor Night (2003)' }) as HTMLInputElement).checked).toBe(true);
    fireEvent.click(within(dialog).getByRole('button', { name: 'Preview' }));
    fireEvent.click(await within(dialog).findByRole('button', { name: 'Apply' }));
    await waitFor(() => expect(posts(t.calls, APPLY).map((c) => c.body)).toEqual([{ action: 'move', file_ids: ['file_b'], target_item_id: 'itm_2' }]));
  });

  it('a typed search asks the server for the title and year, or the ID', async () => {
    const t = setup();
    await openDetails(t);
    const dialog = await openFix();
    expect(within(dialog).getByRole('search', { name: 'Look for the right film' })).toBeTruthy();
    const search = within(dialog).getByLabelText('Look for another film');
    fireEvent.input(search, { target: { value: 'Harbor Night (2003)' } });
    fireEvent.submit(search.closest('form')!);
    await waitFor(() => expect(t.calls.map((c) => c.path)).toContain('/api/v1/items/itm_1/match-candidates?title=Harbor%20Night&year=2003'));
    fireEvent.input(search, { target: { value: 'tmdb:900101' } });
    fireEvent.submit(search.closest('form')!);
    await waitFor(() => expect(t.calls.map((c) => c.path)).toContain('/api/v1/items/itm_1/match-candidates?id=tmdb%3A900101'));
    await waitFor(() => expect(within(dialog).getByText(/Looked for “Harbor Light”, 2001: 1 match found\./)).toBeTruthy());
    // A badly typed ID is said under the box, and never sent.
    const before = t.calls.length;
    fireEvent.input(search, { target: { value: 'tmdb:abc' } });
    fireEvent.submit(search.closest('form')!);
    await waitFor(() => expect(description(search)).toMatch(/That ID doesn’t read right/));
    expect(t.calls.length).toBe(before);
  });

  it('says the 409 for a move that would leave watch history with no files beside the Preview button', async () => {
    const t = setup();
    t.state.detail = detail(joined, [fileA]);
    t.state.preview = () =>
      json(409, {
        type: 'urn:mp:problem',
        status: 409,
        code: 'REQUEST.NOT_ALLOWED',
        title: 'This would leave an item with watch history and no files.',
        detail: '2 profile(s) have watch history on this item, and moving its last file would hide it.',
        correlation_id: 'c',
        retryable: false,
      });
    await openDetails(t);
    const dialog = await openFix();
    // One file: it's ticked already, and a split isn't offered.
    expect((within(dialog).getByRole('checkbox', { name: 'a/Harbor Light (2001).mkv' }) as HTMLInputElement).checked).toBe(true);
    expect((within(dialog).getByRole('radio', { name: /^None of these/ }) as HTMLInputElement).disabled).toBe(true);
    fireEvent.click(await within(dialog).findByRole('radio', { name: 'Move the ticked files to Harbor Night (2003)' }));
    const preview = within(dialog).getByRole('button', { name: 'Preview' });
    fireEvent.click(preview);
    const alert = await within(dialog).findByRole('alert');
    expect(alert.textContent).toBe(
      "Not allowed: 2 profiles have watch history on Harbor Light (2001), and moving its last file would leave that history with nothing to play. Move the other item's files here instead, or set this item's title, year and IDs by hand.",
    );
    expect(description(preview)).toBe(alert.textContent);
    // Still on the first step: nothing previewed, nothing applied.
    expect(within(dialog).queryByRole('heading', { name: /Nothing has changed yet/ })).toBeNull();
    expect(posts(t.calls, APPLY)).toHaveLength(0);
  });

  it('a 409 at Apply is said beside Apply', async () => {
    const t = setup();
    t.state.apply = () => problem(409, 'REQUEST.NOT_ALLOWED', 'This would leave an item with watch history and no files.');
    await openDetails(t);
    const dialog = await openFix();
    fireEvent.click(within(dialog).getByRole('checkbox', { name: 'b/Harbor Light (2001).mkv' }));
    fireEvent.click(within(dialog).getByRole('radio', { name: /^None of these/ }));
    fireEvent.click(within(dialog).getByRole('radio', { name: 'The new film, made from the ticked files' }));
    fireEvent.click(within(dialog).getByRole('button', { name: 'Preview' }));
    const apply = await within(dialog).findByRole('button', { name: 'Apply' });
    expect(posts(t.calls, PREVIEW).at(-1)?.body).toEqual({ action: 'split', file_ids: ['file_b'], watch_history: 'moves' });
    fireEvent.click(apply);
    const alert = await within(dialog).findByRole('alert');
    expect(alert.textContent).toMatch(/^Not allowed: Harbor Light \(2001\) has watch history/);
    expect(description(apply)).toBe(alert.textContent);
    expect(screen.getByRole('dialog')).toBeTruthy();
  });

  it('sets the title, year and IDs by hand, starting from what the item has', async () => {
    const t = setup();
    t.state.preview = () =>
      json(200, { applied: false, read_again: false, items: [{ ...splitPreview.items[0]!, after: facts('Harbor Lights', 2002, ['file_a', 'file_b'], 2, ['title', 'year']) }], moved_files: [] });
    t.state.apply = () => json(200, { applied: true, read_again: false, items: [], moved_files: [] });
    await openDetails(t);
    const dialog = await openFix();
    fireEvent.click(within(dialog).getByRole('radio', { name: /^This film is right/ }));
    const title = within(dialog).getByLabelText('Title') as HTMLInputElement;
    expect(title.value).toBe('Harbor Light');
    expect((within(dialog).getByLabelText('Year') as HTMLInputElement).value).toBe('2001');
    fireEvent.input(title, { target: { value: 'Harbor Lights' } });
    fireEvent.input(within(dialog).getByLabelText('Year'), { target: { value: '2002' } });
    const ids = within(dialog).getByLabelText('IDs');
    fireEvent.input(ids, { target: { value: 'tmdb:1 tmdb:2' } });
    fireEvent.click(within(dialog).getByRole('button', { name: 'Preview' }));
    await waitFor(() => expect(description(ids)).toMatch(/Give one TMDB ID only/));
    expect(document.activeElement).toBe(ids);
    fireEvent.input(ids, { target: { value: 'tmdb:900101 tt9000101' } });
    fireEvent.click(within(dialog).getByRole('button', { name: 'Preview' }));
    await within(dialog).findByRole('heading', { name: /Nothing has changed yet/ });
    expect(posts(t.calls, PREVIEW).at(-1)?.body).toEqual({
      action: 'edit',
      title: 'Harbor Lights',
      year: 2002,
      external_ids: [{ provider: 'tmdb', value: '900101' }, { provider: 'imdb', value: 'tt9000101' }],
    });
    expect(dialog.textContent).not.toMatch(/reads these files again/);
    fireEvent.click(within(dialog).getByRole('button', { name: 'Apply' }));
    await waitFor(() => expect(screen.getByRole('status').textContent).toBe('Saved. The title, year and IDs you set are locked.'));
  });

  it('opens the item the last file moved to when this one goes', async () => {
    const t = setup();
    const gone: FixMatchResult = {
      applied: true,
      read_again: true,
      items: [{ id: 'itm_1', kind: 'movie', outcome: 'removed', before: facts('Harbor Light', 2001, ['file_b'], 0) }, movePreview.items[1]!],
      moved_files: [{ file_id: 'file_b', relative_path: fileB.relative_path, from_item_id: 'itm_1', to_item_id: 'itm_2' }],
    };
    t.state.detail = detail(joined, [fileB]);
    t.state.preview = () => json(200, { ...gone, applied: false });
    t.state.apply = () => json(200, gone);
    await openDetails(t);
    const dialog = await openFix();
    fireEvent.click(await within(dialog).findByRole('radio', { name: 'Move the ticked files to Harbor Night (2003)' }));
    fireEvent.click(within(dialog).getByRole('button', { name: 'Preview' }));
    expect(await within(dialog).findByRole('table', { name: 'Harbor Light (2001): goes, as it has no files left' })).toBeTruthy();
    fireEvent.click(within(dialog).getByRole('button', { name: 'Apply' }));
    await screen.findByRole('heading', { level: 1, name: 'Harbor Night' });
    await waitFor(() => expect(screen.getByRole('status').textContent).toMatch(/^Done\. 1 file changed item/));
  });

  it('a 403 says this account may not, inside the dialog', async () => {
    const t = setup();
    t.state.candidates = () => problem(403, 'AUTH.FORBIDDEN', 'No');
    await openDetails(t);
    const dialog = await openFix();
    expect((await within(dialog).findByRole('alert')).textContent).toBe("This account can't fix matches. Ask the person who runs this server.");
  });

  it('works from the keyboard: Tab to Fix match, arrows through the choices, Escape back to Fix match', async () => {
    const t = setup();
    await openDetails(t);
    const user = userEvent.setup();
    const open = screen.getByRole('button', { name: 'Fix match' });
    expect(open.getAttribute('aria-haspopup')).toBe('dialog');
    open.focus();
    await user.keyboard('{Enter}');
    const dialog = await screen.findByRole('dialog', { name: 'Fix the match for Harbor Light (2001)' });
    // Focus starts inside, on the first file.
    await waitFor(() => expect(document.activeElement).toBe(within(dialog).getByRole('checkbox', { name: 'a/Harbor Light (2001).mkv' })));
    await user.keyboard(' ');
    expect((document.activeElement as HTMLInputElement).checked).toBe(true);
    const target = await within(dialog).findByRole('radio', { name: 'Move the ticked files to Harbor Night (2003)' });
    target.focus();
    await user.keyboard('{ArrowDown}');
    expect(document.activeElement).toBe(within(dialog).getByRole('radio', { name: /^None of these/ }));
    expect((document.activeElement as HTMLInputElement).checked).toBe(true);
    // Each choice says what it does, for a screen reader too.
    expect(description(document.activeElement!)).toBe('For two films wrongly joined as one.');
    expect(description(within(dialog).getByRole('radio', { name: /^This film is right/ }))).toBe('What you set is locked: no scan changes it.');
    await user.keyboard('{Escape}');
    await waitFor(() => expect(screen.queryByRole('dialog')).toBeNull());
    await waitFor(() => expect(document.activeElement).toBe(screen.getByRole('button', { name: 'Fix match' })));
    expect(posts(t.calls, PREVIEW)).toHaveLength(0);
  });
});
