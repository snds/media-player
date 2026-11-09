// WEB-036 with SRV-037 in the app: PIN entry in the shared Dialog, each of the server's PIN rules, the
// lockout, the outside-viewing-hours screen, every screen reading again after a switch, focus after it,
// and Profiles and PINs. The server is the stand-in in fake-family.ts; the real one is in web/e2e.
import { cleanup, fireEvent, render, screen, waitFor, within } from '@solidjs/testing-library';
import { afterEach, describe, expect, it } from 'vitest';
import type { DeviceCaps } from '@web/capabilities';
import { FakeAdapter, type PlayerAdapter } from '@web/player';
import { App, type AppDeps } from './App';
import { family, LOCK_SECS, mia, PASSWORD, type FamilyOptions } from './fake-family';
import { manualTime, memoryStorage } from './fake-session';

afterEach(cleanup);

const ORIGIN = 'http://127.0.0.1:8096';
const MIA_PIN = '4071';
const BEN_PIN = '2468';
const weekdays = [{ days: ['monday', 'tuesday', 'wednesday', 'thursday', 'friday'] as const, from: '15:30', until: '19:00' }].map((w) => ({ ...w, days: [...w.days] }));

function setup(options: FamilyOptions = {}) {
  const server = family(options);
  const memory = memoryStorage();
  const time = manualTime();
  const deps: AppDeps = {
    origin: ORIGIN,
    fetch: server.fetch,
    probe: async () => ({ schema_version: 1 }) as unknown as DeviceCaps,
    createPlayer: () => new FakeAdapter({ durationMs: 6000 }) as PlayerAdapter,
    sleep: async () => {},
    memory,
    now: time.now,
    setTimer: time.setTimer,
  };
  render(() => <App mode={{ form: 'desktop', theme: 'cinema', motion: 'full' }} deps={deps} />);
  return { ...server, memory, time };
}

async function signIn() {
  fireEvent.input(await screen.findByLabelText('Username'), { target: { value: 'owner' } });
  fireEvent.input(screen.getByLabelText('Password'), { target: { value: PASSWORD } });
  fireEvent.click(screen.getByRole('button', { name: 'Sign in' }));
}

type Calls = ReturnType<typeof setup>['calls'];
const switchCalls = (calls: Calls) => calls.filter((c) => c.path === '/api/v1/auth/session/profile');
const busyGone = () => waitFor(() => expect(screen.queryByText(/…$/, { selector: '.app__status' })).toBeNull());

/** Signs in and picks Mia from the picker (entering a child's profile needs no PIN). */
async function onMia(options: FamilyOptions = {}) {
  const t = setup({ pins: { [mia.id]: MIA_PIN }, ...options });
  await signIn();
  fireEvent.click(await screen.findByRole('button', { name: /^Mia/ }));
  await screen.findByText('Watching as Mia');
  await busyGone();
  return t;
}

/** Opens the PIN dialog from the account bar's Switch profile. */
async function askToLeave() {
  fireEvent.click(screen.getByRole('button', { name: 'Switch profile' }));
  return screen.findByRole('dialog', { name: "Enter Mia's PIN" });
}

const pinField = () => screen.getByLabelText('PIN') as HTMLInputElement;
function typePin(value: string) {
  const field = pinField();
  field.value = value;
  fireEvent.input(field);
}
const send = () => fireEvent.submit(pinField().closest('form')!);

describe("leaving a child's profile needs the child's PIN", () => {
  it('Switch profile asks for the PIN in a dialog that names no other profile; the right PIN opens the picker on everyone', async () => {
    const { calls, memory } = await onMia();
    expect(JSON.parse(memory.getItem('mp-last-profile')!)).toMatchObject({ profileId: 'prf_kids' });
    expect(switchCalls(calls).map((c) => c.body)).toEqual([{ profile_id: 'prf_kids' }]);
    const dialog = await askToLeave();
    expect(within(dialog).getByText("Leaving Mia's profile needs its PIN. Ask a grown-up if you don't know it.")).toBeTruthy();
    expect(document.body.textContent).not.toMatch(/Sam/);
    typePin(MIA_PIN);
    send();
    await screen.findByRole('heading', { name: "Who's watching?" });
    // The child's PIN, sent to move back to the grown-up profile the child's was entered from.
    expect(switchCalls(calls).at(-1)!.body).toEqual({ profile_id: 'prf_1', pin: MIA_PIN });
    expect(screen.queryByRole('dialog')).toBeNull();
    // Focus on the profile just left; picking Sam, which the device is on now, needs nothing more.
    expect(document.activeElement).toBe(screen.getByRole('button', { name: 'Mia, kids profile, 2 of 2, used last time' }));
    fireEvent.click(screen.getByRole('button', { name: /^Sam/ }));
    await screen.findByText('Watching as Sam');
    expect(switchCalls(calls)).toHaveLength(2);
    // Sam is the choice now, so the next sign-in here goes to Sam, not back to Mia.
    await waitFor(() => expect(JSON.parse(memory.getItem('mp-last-profile')!)).toMatchObject({ profileId: 'prf_1' }));
  });

  it('the way back is kept across a reload, so the PIN still works there', async () => {
    const jar = {};
    const t = await onMia({ jar });
    cleanup();
    const again = family({ jar, pins: t.pins });
    const time = manualTime();
    render(() => (
      <App
        mode={{ form: 'desktop', theme: 'cinema', motion: 'full' }}
        deps={{ origin: ORIGIN, fetch: again.fetch, probe: async () => ({}) as DeviceCaps, createPlayer: () => new FakeAdapter() as PlayerAdapter, memory: t.memory, now: time.now, setTimer: time.setTimer }}
      />
    ));
    await screen.findByText('Watching as Mia');
    await busyGone();
    await askToLeave();
    typePin(MIA_PIN);
    send();
    await screen.findByRole('heading', { name: "Who's watching?" });
    expect(again.switches).toEqual([{ from: 'prf_kids', to: 'prf_1', pin: MIA_PIN }]);
  });

  it("with no way back known (a kids profile signed in straight), it offers the account password, not a PIN that can't be used", async () => {
    const t = await onMia();
    t.memory.map.clear();
    cleanup();
    const again = family({ jar: t.jar, pins: t.pins });
    render(() => (
      <App
        mode={{ form: 'desktop', theme: 'cinema', motion: 'full' }}
        deps={{ origin: ORIGIN, fetch: again.fetch, probe: async () => ({}) as DeviceCaps, createPlayer: () => new FakeAdapter() as PlayerAdapter, memory: memoryStorage(), setTimer: () => () => {} }}
      />
    ));
    await screen.findByText('Watching as Mia');
    await busyGone();
    fireEvent.click(screen.getByRole('button', { name: 'Switch profile' }));
    await screen.findByRole('heading', { name: 'Switch profile' });
    expect(screen.queryByRole('dialog')).toBeNull();
  });
});

describe("a child's profile with no PIN can't be left this way", () => {
  it('says so without asking the server, and the account password is the way out', async () => {
    const { calls } = await onMia({ pins: {} });
    fireEvent.click(screen.getByRole('button', { name: 'Switch profile' }));
    await screen.findByRole('heading', { name: 'This profile has no PIN' });
    expect(switchCalls(calls)).toHaveLength(1);
    expect(screen.getByRole('button', { name: 'Use the account password' })).toBeTruthy();
  });

  it("when the PIN was taken away meanwhile, the server's AUTH.FORBIDDEN is said beside the field", async () => {
    const t = await onMia();
    delete t.pins[mia.id];
    await askToLeave();
    typePin(MIA_PIN);
    send();
    await waitFor(() => expect(pinField().getAttribute('aria-invalid')).toBe('true'));
    expect(screen.getByRole('alert').textContent).toBe("Mia's profile has no PIN, so it can't be left this way. Use the account password instead.");
    expect(screen.getByText('Watching as Mia')).toBeTruthy();
  });
});

describe("entering a grown-up's profile with a PIN needs that PIN", () => {
  it('the picker says which profiles ask for a PIN; Ben asks for his, Mia for none', async () => {
    const { calls } = setup({ withBen: true, pins: { prf_ben: BEN_PIN, [mia.id]: MIA_PIN } });
    await signIn();
    await screen.findByRole('heading', { name: "Who's watching?" });
    const benButton = screen.getByRole('button', { name: 'Ben, profile, needs a PIN, 3 of 3' });
    expect(benButton.textContent).toContain('PIN');
    // A child's PIN is for leaving it, never for going in.
    expect(screen.getByRole('button', { name: 'Mia, kids profile, 2 of 3' })).toBeTruthy();
    fireEvent.click(benButton);
    const dialog = await screen.findByRole('dialog', { name: "Enter Ben's PIN" });
    expect(within(dialog).getByText("Ben's profile has a PIN. Enter it to watch as Ben.")).toBeTruthy();
    expect(switchCalls(calls)).toHaveLength(0);
    typePin(BEN_PIN);
    send();
    await screen.findByText('Watching as Ben');
    expect(switchCalls(calls).map((c) => c.body)).toEqual([{ profile_id: 'prf_ben', pin: BEN_PIN }]);
  });

  it('Cancel or Escape closes the dialog with nothing sent, and focus goes back to the profile that opened it', async () => {
    const { calls } = setup({ withBen: true, pins: { prf_ben: BEN_PIN } });
    await signIn();
    await screen.findByRole('heading', { name: "Who's watching?" });
    const benButton = screen.getByRole('button', { name: /^Ben/ });
    benButton.focus();
    fireEvent.click(benButton);
    await screen.findByRole('dialog');
    await waitFor(() => expect(document.activeElement).toBe(pinField()));
    fireEvent.keyDown(pinField(), { key: 'Escape' });
    await waitFor(() => expect(screen.queryByRole('dialog')).toBeNull());
    await waitFor(() => expect(document.activeElement).toBe(benButton));
    fireEvent.click(benButton);
    await screen.findByRole('dialog');
    fireEvent.click(screen.getByRole('button', { name: 'Cancel' }));
    await waitFor(() => expect(screen.queryByRole('dialog')).toBeNull());
    expect(switchCalls(calls)).toHaveLength(0);
  });
});

describe('wrong PINs, and the lockout', () => {
  it('a wrong PIN is said beside the field, tied to it, the field is emptied and keeps focus, and nothing changes', async () => {
    const { calls } = await onMia();
    await askToLeave();
    typePin('1111');
    send();
    await waitFor(() => expect(pinField().getAttribute('aria-invalid')).toBe('true'));
    const field = pinField();
    const error = screen.getByRole('alert');
    expect(error.textContent).toBe("That PIN didn't match. Try again.");
    expect(field.getAttribute('aria-describedby')).toContain(error.id);
    expect(field.value).toBe('');
    expect(document.activeElement).toBe(field);
    expect(switchCalls(calls).at(-1)!.body).toEqual({ profile_id: 'prf_1', pin: '1111' });
    expect(screen.getByText('Watching as Mia')).toBeTruthy();
  });

  it('after five wrong the server locks it: said in plain words with when it ends, Continue waits, and a dialog opened again still knows', async () => {
    const t = await onMia();
    await askToLeave();
    for (let i = 0; i < 5; i++) {
      typePin('1111');
      send();
      await waitFor(() => expect(switchCalls(t.calls)).toHaveLength(i + 2));
      await waitFor(() => expect(screen.getByRole('button', { name: 'Continue' }).getAttribute('aria-busy')).toBeNull());
    }
    // The sixth, even the right one, meets the lock.
    typePin(MIA_PIN);
    send();
    const alert = await screen.findByText(/Too many wrong PINs/);
    expect(alert.textContent).toMatch(/^Too many wrong PINs, so Mia's PIN is locked for now\. Even the right PIN won't work until the lock ends\. Try again in 15 minutes, at .+\.$/);
    expect((screen.getByRole('button', { name: 'Continue' }) as HTMLButtonElement).disabled).toBe(true);
    const sent = switchCalls(t.calls).length;

    // Closed and opened again: still locked, without asking the server.
    fireEvent.click(screen.getByRole('button', { name: 'Cancel' }));
    await waitFor(() => expect(screen.queryByRole('dialog')).toBeNull());
    await askToLeave();
    expect(screen.getByRole('alert').textContent).toMatch(/Try again in 15 minutes/);
    typePin(MIA_PIN);
    send();
    expect(switchCalls(t.calls)).toHaveLength(sent);

    // When the lock ends on the server's clock, Continue works again.
    t.time.advance(LOCK_SECS * 1000);
    await waitFor(() => expect((screen.getByRole('button', { name: 'Continue' }) as HTMLButtonElement).disabled).toBe(false));
    expect(screen.queryByRole('alert')?.textContent ?? '').toBe('');
  });
});

describe('PIN entry for a keyboard and a screen reader', () => {
  it('keeps digits only, hides them, says how many and never which, and checks the length before sending', async () => {
    const { calls } = await onMia();
    await askToLeave();
    const field = pinField();
    expect(field.type).toBe('password');
    expect(field.getAttribute('inputmode')).toBe('numeric');
    expect(field.getAttribute('autocomplete')).toBe('off');
    expect(field.maxLength).toBe(8);
    const hint = screen.getByText('4 to 8 digits.');
    expect(field.getAttribute('aria-describedby')).toContain(hint.id);
    typePin('4a0 7');
    expect(field.value).toBe('407');
    const counts = screen.getAllByRole('status').find((s) => /digits? entered/.test(s.textContent ?? ''))!;
    expect(counts.textContent).toBe('3 digits entered');
    expect(counts.textContent).not.toContain('407');
    const before = switchCalls(calls).length;
    send();
    await waitFor(() => expect(screen.getByRole('alert').textContent).toBe('A PIN is 4 to 8 digits.'));
    expect(switchCalls(calls)).toHaveLength(before);
  });

  it('Enter in the field sends it, as a form', async () => {
    const { calls } = await onMia();
    await askToLeave();
    typePin(MIA_PIN);
    // A submit from the field is what Enter does in a browser.
    fireEvent.submit(pinField().form!);
    await screen.findByRole('heading', { name: "Who's watching?" });
    expect(switchCalls(calls).at(-1)!.body).toMatchObject({ pin: MIA_PIN });
  });
});

describe('after a switch every screen reads again for the new profile', () => {
  it("nothing of Mia's is left on screen, focus goes to Home's heading, and the new profile is said", async () => {
    const t = await onMia();
    expect(screen.getByRole('button', { name: 'Kids' })).toBeTruthy();
    await askToLeave();
    typePin(MIA_PIN);
    send();
    await screen.findByRole('heading', { name: "Who's watching?" });
    expect(screen.queryByRole('button', { name: 'Kids' })).toBeNull();
    expect(screen.queryByText(/Kids film/)).toBeNull();
    // From the picker, as Sam, to Sam: Home reads again as Sam.
    const libraries = t.calls.filter((c) => c.path === '/api/v1/libraries').length;
    fireEvent.click(screen.getByRole('button', { name: /^Sam/ }));
    await screen.findByRole('button', { name: 'Films' });
    expect(t.calls.filter((c) => c.path === '/api/v1/libraries').length).toBeGreaterThan(libraries);
    expect(screen.queryByRole('button', { name: 'Kids' })).toBeNull();
  });

  it("a grown-up's switch into a kids profile moves focus to the new Home's heading and says whose it is", async () => {
    setup();
    await signIn();
    fireEvent.click(await screen.findByRole('button', { name: /^Sam/ }));
    await screen.findByRole('button', { name: 'Films' });
    await busyGone();
    fireEvent.click(screen.getByRole('button', { name: 'Switch profile' }));
    fireEvent.click(await screen.findByRole('button', { name: /^Mia/ }));
    await screen.findByRole('button', { name: 'Kids' });
    await waitFor(() => expect(document.activeElement).toBe(screen.getByRole('heading', { level: 1, name: 'Home' })));
    expect(screen.getByTestId('switch-announcement').textContent).toBe("Switched to Mia's profile.");
    expect(screen.getByTestId('switch-announcement').getAttribute('aria-live')).toBe('polite');
  });

  it("Settings is the new profile's after a switch, never the last one's", async () => {
    const t = setup();
    await signIn();
    fireEvent.click(await screen.findByRole('button', { name: /^Sam/ }));
    await screen.findByRole('button', { name: 'Films' });
    await busyGone();
    fireEvent.click(screen.getByRole('button', { name: 'Settings' }));
    const size = (await screen.findByLabelText('Text size')) as HTMLSelectElement;
    fireEvent.change(size, { target: { value: 'largest' } });
    fireEvent.click(screen.getByRole('button', { name: 'Save settings' }));
    await waitFor(() => expect(t.calls.some((c) => c.method === 'PUT' && c.path === '/api/v1/profiles/prf_1/settings')).toBe(true));
    await screen.findByText('Saved. Your other devices get them too.');
    fireEvent.click(screen.getByRole('button', { name: 'Switch profile' }));
    fireEvent.click(await screen.findByRole('button', { name: /^Mia/ }));
    await screen.findByText('Watching as Mia');
    await busyGone();
    fireEvent.click(screen.getByRole('button', { name: 'Settings' }));
    await screen.findByRole('heading', { level: 1, name: 'Settings for Mia' });
    expect(((await screen.findByLabelText('Text size')) as HTMLSelectElement).value).toBe('medium');
    expect(t.calls.some((c) => c.path === '/api/v1/profiles/prf_kids/settings')).toBe(true);
  });
});

describe("outside a child's viewing hours", () => {
  it('a calm screen instead of Home, with the hours from the session, focus on its heading, and no content asked for', async () => {
    const { calls } = await onMia({ outside: new Set([mia.id]), windows: weekdays });
    const heading = await screen.findByRole('heading', { level: 1, name: "It's outside viewing hours" });
    await waitFor(() => expect(document.activeElement).toBe(heading));
    expect(screen.getByText("Mia's profile can be used at these times:")).toBeTruthy();
    expect(screen.getByRole('listitem').textContent).toBe('Monday to Friday, 15:30 to 19:00');
    expect(screen.getByText(/Times are on the server's clock/)).toBeTruthy();
    expect(screen.queryByRole('alert')).toBeNull();
    expect(screen.queryByRole('combobox', { name: 'Search' })).toBeNull();
    // The picker came straight after sign-in, so no Home was read, and nothing has been asked for as Mia.
    const asMia = calls.filter((c) => c.path === '/api/v1/libraries' || c.path === '/api/v1/home');
    expect(asMia).toHaveLength(0);
  });

  it('Switch profile there asks for the PIN, and the right one leaves', async () => {
    const t = await onMia({ outside: new Set([mia.id]), windows: weekdays });
    await screen.findByRole('heading', { name: "It's outside viewing hours" });
    fireEvent.click(within(screen.getByRole('region', { name: "It's outside viewing hours" })).getByRole('button', { name: 'Switch profile' }));
    await screen.findByRole('dialog', { name: "Enter Mia's PIN" });
    typePin(MIA_PIN);
    send();
    await screen.findByRole('heading', { name: "Who's watching?" });
    expect(t.switches.at(-1)).toEqual({ from: 'prf_kids', to: 'prf_1', pin: MIA_PIN });
  });

  it('hours that end while the profile is in use: the next refused read shows the screen, not an error; Check again goes back once they open', async () => {
    const t = await onMia({ windows: weekdays });
    t.outside.add(mia.id);
    fireEvent.click(screen.getByRole('button', { name: 'Settings' }));
    await screen.findByRole('heading', { level: 1, name: 'Settings for Mia' });
    fireEvent.click(screen.getByRole('button', { name: 'Back to Home' }));
    await screen.findByRole('heading', { name: "It's outside viewing hours" });
    expect(screen.queryByRole('alert')).toBeNull();
    fireEvent.click(screen.getByRole('button', { name: 'Check again' }));
    await busyGone();
    expect(screen.getByRole('heading', { name: "It's outside viewing hours" })).toBeTruthy();
    t.outside.delete(mia.id);
    fireEvent.click(screen.getByRole('button', { name: 'Check again' }));
    await screen.findByRole('button', { name: 'Kids' });
  });

  it('a profile that may never be used says so', async () => {
    await onMia({ outside: new Set([mia.id]), windows: [] });
    await screen.findByText("Mia's profile isn't set to be used at any time just now.");
  });
});

describe('Profiles and PINs', () => {
  async function openAdmin(options: FamilyOptions = {}) {
    const t = setup({ timeZone: 'Europe/London', ...options });
    await signIn();
    fireEvent.click(await screen.findByRole('button', { name: /^Sam/ }));
    await screen.findByRole('button', { name: 'Films' });
    await busyGone();
    fireEvent.click(screen.getByRole('button', { name: 'Profiles and PINs' }));
    await screen.findByRole('heading', { level: 1, name: 'Profiles and PINs' });
    await screen.findByRole('heading', { name: 'Your profiles' });
    return t;
  }

  it("lists the account's profiles, names the server's time zone, and sets a child's PIN, with a bad one said beside the field", async () => {
    const t = await openAdmin();
    expect(screen.getByText("Times are on the server's clock, in the Europe/London time zone, never this device's.")).toBeTruthy();
    expect(screen.getByText(/^Mia/, { selector: 'span' }).textContent).toBe('Mia (kids profile)');
    fireEvent.click(screen.getByRole('button', { name: "Edit Mia's PIN and viewing hours" }));
    await screen.findByRole('heading', { name: 'Mia, kids profile' });
    const field = screen.getByLabelText('PIN') as HTMLInputElement;
    field.value = '12';
    fireEvent.input(field);
    fireEvent.click(screen.getByRole('button', { name: 'Save PIN' }));
    await waitFor(() => expect(field.getAttribute('aria-invalid')).toBe('true'));
    expect(document.activeElement).toBe(field);
    expect(t.calls.some((c) => c.path === '/api/v1/profiles/prf_kids/pin')).toBe(false);
    field.value = '40x71';
    fireEvent.input(field);
    expect(field.value).toBe('4071');
    fireEvent.click(screen.getByRole('button', { name: 'Save PIN' }));
    await screen.findByText("Mia's PIN is saved.");
    expect(t.calls.find((c) => c.path === '/api/v1/profiles/prf_kids/pin')!.body).toEqual({ pin: '4071' });
    expect(t.pins[mia.id]).toBe('4071');
    expect(screen.getAllByText('Has a PIN')).toHaveLength(1);
    // Taking it away is offered once there is one.
    fireEvent.click(screen.getByRole('button', { name: 'Take the PIN away' }));
    await screen.findByText("Mia's PIN is taken away.");
    expect(t.calls.filter((c) => c.path === '/api/v1/profiles/prf_kids/pin').at(-1)!.body).toEqual({ pin: null });
  });

  it("sets a child's viewing hours: days, start and end, with errors beside their fields and the first focused", async () => {
    const t = await openAdmin();
    fireEvent.click(screen.getByRole('button', { name: "Edit Mia's PIN and viewing hours" }));
    await screen.findByRole('heading', { name: 'Mia, kids profile' });
    fireEvent.change(screen.getByLabelText('When can Mia watch?'), { target: { value: 'windows' } });
    const group = screen.getByRole('group', { name: 'Times 1' });
    for (const day of ['Saturday', 'Sunday']) fireEvent.click(within(group).getByLabelText(day));
    const until = within(group).getByLabelText('Until') as HTMLInputElement;
    fireEvent.input(within(group).getByLabelText('From'), { target: { value: '15:30' } });
    fireEvent.input(until, { target: { value: '15:00' } });
    fireEvent.click(screen.getByRole('button', { name: 'Save viewing hours' }));
    await waitFor(() => expect(until.getAttribute('aria-invalid')).toBe('true'));
    await waitFor(() => expect(document.activeElement).toBe(until));
    expect(t.calls.some((c) => c.path.endsWith('/time-windows'))).toBe(false);
    fireEvent.input(until, { target: { value: '19:00' } });
    fireEvent.click(screen.getByRole('button', { name: 'Save viewing hours' }));
    await screen.findByText("Mia's viewing hours are saved.");
    expect(t.calls.find((c) => c.path === '/api/v1/profiles/prf_kids/time-windows')!.body).toEqual({
      time_windows: [{ days: ['monday', 'tuesday', 'wednesday', 'thursday', 'friday'], from: '15:30', until: '19:00' }],
    });
    expect(screen.getByText('Monday to Friday, 15:30 to 19:00')).toBeTruthy();
    // Any time sends null, which takes the limit away.
    fireEvent.change(screen.getByLabelText('When can Mia watch?'), { target: { value: 'any' } });
    fireEvent.click(screen.getByRole('button', { name: 'Save viewing hours' }));
    await waitFor(() => expect(t.windows()).toBeNull());
  });

  it("a grown-up's profile has a PIN and no viewing hours; a sign-in that can't read the server's settings is told the times are the server's", async () => {
    await openAdmin({ timeZone: undefined });
    expect(screen.getByText("Times are on the server's clock, in its time zone, never this device's.")).toBeTruthy();
    fireEvent.click(screen.getByRole('button', { name: "Edit Sam's PIN" }));
    await screen.findByRole('heading', { name: 'Sam' });
    expect(screen.getByText(/Asked for when switching into Sam's profile/)).toBeTruthy();
    expect(screen.queryByLabelText(/When can Sam watch/)).toBeNull();
  });

  it("a child's profile is never offered Profiles and PINs", async () => {
    await onMia();
    expect(screen.queryByRole('button', { name: 'Profiles and PINs' })).toBeNull();
  });
});
