import { createEffect, createMemo, createSignal, For, lazy, Match, on, onCleanup, onMount, Show, Suspense, Switch, untrack, type Accessor, type JSX } from 'solid-js';
import { ApiProblem, type Library, type MediaFile, type StartPlaybackResult } from '@web/api';
import type { FixMatchResult } from './fix-match';
import type { HealthEvent } from './HealthCard';
import type { SessionEvent } from './OverviewScreen';
import type { DeviceCaps } from '@web/capabilities';
import { startFocus } from '@web/focus';
import { CachedReads, memoryCache, noCache, type CacheStore, type From } from '@web/data';
import type { PlayerAdapter } from '@web/player';
import { readThemeChoice, StreamDetails, type DSMode, type ThemeKeeper } from '@web/ui';
import type { CacheScope } from '@web/data';
import { DetailsScreen, HomeScreen, LibraryScreen } from './ItemScreens';
import { itemName, type HomeRails, type Item, type ItemDetail } from './items';
import { EventChannel, type SocketLike } from './live-channel';
import { scanLine, type LiveEvent } from './live-events';
import { LiveTabs, type BroadcastLike, type LiveMessage } from './live-tabs';
import type { LibraryNote } from './libraries';
import { NotAllowed } from './NotAllowed';
import { ProfilePicker } from './ProfilePicker';
import { ProgressReporter, watchPlayback } from './progress';
import { focusFirst, pinNeeded, ProfileMemory, shouldAsk } from './profiles';
import {
  eventTicketUrl,
  getHome,
  getItem,
  isOutsideHours,
  libraryName,
  listItems,
  listLibraries,
  listProfiles,
  mediaRefFor,
  sayError,
  start,
  stopSession,
  switchProfile,
  whoAmI,
  type Profile,
  type SwitchOutcome,
  type Who,
} from './server';
import { SessionKeeper, type EndReason, type LocksLike, type StorageLike } from './session';

// The admin overview (WEB-076) is fetched only when an admin opens it, so nobody else downloads it.
const Overview = lazy(() => import('./OverviewScreen').then((m) => ({ default: m.OverviewScreen })));
/** The permission that opens the overview. Kept here as well as in admin.ts so this file doesn't pull that module into the first download. */
const MANAGE_PLAYBACK = 'manage_playback';
/** The permission that shows the server health card on the overview (SRV-048). Kept here as well as in health.ts for the same reason. */
const MANAGE_SERVER = 'manage_server';
// The queue of devices asking to join from the local network (WEB-039, SRV-039), also fetched only when opened.
const Pairing = lazy(() => import('./PairingScreen').then((m) => ({ default: m.PairingScreen })));
/** The permission that opens the queue. Kept here as well as in pairing.ts for the same reason. */
const MANAGE_DEVICES = 'manage_devices';
// The page for a TV's short code (WEB-039, RFC 8628), at the address the TV shows. Fetched only when opened.
const DeviceCode = lazy(() => import('./DeviceCodeScreen').then((m) => ({ default: m.DeviceCodeScreen })));
/** The permission that lets a sign-in approve devices for its own profiles. Members have it too. */
const APPROVE_DEVICES = 'approve_devices';
// "Add a library" (WEB-072), fetched only when an admin opens it.
const AddLibrary = lazy(() => import('./AddLibraryScreen').then((m) => ({ default: m.AddLibraryScreen })));
/** The permission that opens it. Kept here as well as in add-library.ts for the same reason. */
const MANAGE_LIBRARIES = 'manage_libraries';
// "Manage libraries" (WEB-072): the list, each library's scan and Scan now, and the way to Add a library.
const ManageLibraries = lazy(() => import('./LibrariesScreen').then((m) => ({ default: m.LibrariesScreen })));
// Search in the account bar (WEB-035): its own chunk, fetched once someone is signed in, so the sign-in
// page doesn't carry it.
const Search = lazy(() => import('./SearchBox').then((m) => ({ default: m.SearchBox })));
// The profile's own settings (WEB-037), fetched only when opened.
const Settings = lazy(() => import('./SettingsScreen').then((m) => ({ default: m.SettingsScreen })));
// The player's subtitle menu (WEB-054, WEB-055), fetched only when a film with subtitles starts.
const Subtitles = lazy(() => import('./SubtitleMenu').then((m) => ({ default: m.SubtitleMenu })));
// PIN entry (WEB-036, SRV-037) in the shared Dialog, fetched the first time a PIN is asked for.
const PinEntry = lazy(() => import('./PinDialog').then((m) => ({ default: m.PinDialog })));
// "It's outside viewing hours" (WEB-036), fetched only when a child's profile is outside its hours.
const OutsideHours = lazy(() => import('./OutsideHoursScreen').then((m) => ({ default: m.OutsideHoursScreen })));
// Profiles and PINs (WEB-036): where a grown-up sets PINs and a child's viewing hours. Fetched when opened.
const ProfilesAdmin = lazy(() => import('./ProfilesAdminScreen').then((m) => ({ default: m.ProfilesAdminScreen })));
/** The permissions that open Profiles and PINs. Kept here as well as in profile-admin.ts for the same reason. */
const MANAGE_OWN_PROFILES = 'manage_own_profiles';
const MANAGE_USERS = 'manage_users';
/** Screens with no search field: picking, confirming or leaving a profile, outside viewing hours, and the player. */
const NO_SEARCH = ['profiles', 'confirm', 'player', 'outside', 'leave-blocked'];
/** Screens where the account bar offers no other screens: a profile is being chosen, or a film plays. */
const NO_LINKS = ['profiles', 'confirm', 'player', 'leave-blocked'];

/** What the app needs from the outside, so tests can stand in for the browser and the player. */
export interface AppDeps {
  /** The server's origin. The app is served from the server, so in the browser it's the page's own. */
  origin: string;
  fetch?: typeof globalThis.fetch;
  /** This browser's capability report, measured fresh for each start (WEB-014). */
  probe(): Promise<DeviceCaps>;
  /** A player on this element. Its `id` is the engine's name in the report, such as `mse`. */
  createPlayer(video: HTMLVideoElement): PlayerAdapter;
  sleep?: (ms: number) => Promise<void>;
  /**
   * The cache for libraries and files (WEB-011). Without one, every read goes to the network. Never
   * written on a shared computer, and emptied there (WEB-105).
   */
  cache?: Promise<CacheStore>;
  /**
   * This tab's sessionStorage, only so an old copy of a refresh token saved there before the cookie can
   * be deleted. Nothing about the sign-in is kept in it now.
   */
  storage?: StorageLike | undefined;
  /**
   * localStorage, for the last profile chosen here (WEB-036): IDs and the sign-in name only. Without it,
   * the picker shows at every sign-in to an account with more than one profile.
   */
  memory?: StorageLike | undefined;
  /** navigator.locks, so two tabs never swap the shared sign-in cookie at the same moment. */
  locks?: LocksLike | undefined;
  now?: () => number;
  setTimer?: (fn: () => void, ms: number) => () => void;
  /**
   * The server's event channel (WEB-012), so screens update by themselves when something changes. Without
   * it, a screen changes only when it is read again.
   */
  live?: LiveDeps | undefined;
  /**
   * Set when the app was opened at the address a TV shows (`/link`, WEB-039): after sign-in it goes to the
   * pairing page instead of Home, with the code from `?code=` in the field. See device-code.ts `linkLanding`.
   */
  link?: { code: string | undefined } | undefined;
  /** Called when the person leaves the pairing page they landed on, so a reload starts at Home. */
  leftLink?: (() => void) | undefined;
}

/** What the live updates need from the browser (WEB-012). Web Locks and timers come from AppDeps. */
export interface LiveDeps {
  /** Opens a WebSocket. */
  openSocket(url: string): SocketLike;
  /** A BroadcastChannel to this site's other tabs, or undefined where there is none. */
  broadcast?: (() => BroadcastLike | undefined) | undefined;
  random?: (() => number) | undefined;
  /** Calls `fn` when the network comes back or the page comes into view, so a waiting connection tries now. Returns a cancel. */
  onWake?: ((fn: () => void) => () => void) | undefined;
}

/** How long the app gathers live events before fetching again, so a burst from a scan costs one fetch. */
export const LIVE_REFRESH_DELAY_MS = 250;
/** The latest word on a library's scan, and whether it is that library's first ("Adding", not "Checking"). */
type ScanEvent = Extract<LiveEvent, { type: 'library.scan_progressed' }> & { adding: boolean };

/** How long a finished scan's line stays. */
export const SCAN_DONE_SHOW_MS = 5_000;

/** What the sign-in form says when a sign-in ended by itself. */
export function endedMessage(reason: EndReason): string {
  return reason === 'revoked'
    ? 'This browser was signed out, perhaps from another device. Sign in again.'
    : 'Your sign-in has run out. Sign in again.';
}

type Screen =
  | { name: 'sign-in' }
  | { name: 'restoring' }
  | {
      name: 'profiles';
      profiles: Profile[];
      /** The profile the device is on now: the one the server bound at sign-in, or the one being left. */
      currentId: string;
      focusId: string | undefined;
      lastId: string | undefined;
      /** Right after a sign-in, or from Switch profile, which can be cancelled. */
      mode: 'sign-in' | 'switch';
    }
  | { name: 'confirm'; username: string; child: boolean }
  | { name: 'switching' }
  | { name: 'outside' }
  | { name: 'leave-blocked' }
  | { name: 'profile-admin' }
  | { name: 'home'; libraries: Library[] }
  | { name: 'library'; library: Library; items: Item[]; loading: boolean }
  | { name: 'item'; detail: ItemDetail; childItems: Item[]; back: Back }
  | { name: 'player'; detail: ItemDetail; childItems: Item[]; back: Back; file: MediaFile }
  | { name: 'overview' }
  | { name: 'add-library' }
  | { name: 'libraries' }
  | { name: 'pairing' }
  | { name: 'settings' }
  | { name: 'link'; code: string | undefined };

/** Where a screen's Back button goes: the screen it was opened from, read again. */
interface Back {
  label: string;
  go: () => void;
}

/** One item's page as saved: the item with its versions, and a show's seasons or a season's episodes. */
interface ItemPage {
  detail: ItemDetail;
  childItems: Item[];
}

/**
 * A sign-in under way, from the form or from the account password on Switch profile, until a profile is
 * chosen. No password is kept: a pick other than the profile the server bound moves the device with the
 * profile switch route (SRV-037), which asks for a PIN where one is needed, never the password.
 */
interface Entry {
  username: string;
  shared: boolean;
  /** From Switch profile: always ask, and never go straight to a remembered profile. */
  switching: boolean;
  /** The profile to focus in the picker: when switching, the one being left. */
  focusId?: string | undefined;
}

/** A PIN being asked for: whose it is, why, and which profile the device moves to with it. */
interface PinAsk {
  purpose: 'leave' | 'enter';
  /** The profile whose PIN it is. */
  owner: Profile;
  /** Where the device goes once the PIN is right. */
  targetId: string;
  /** The profile being left, so the way back from a child's profile can be kept. */
  from: Profile | undefined;
  /** After it: Home, or the picker (once a child's profile is left, the picker shows everyone again). */
  then: 'home' | 'picker';
}

/** The server's answer when a sign-in names a profile it no longer has, or one of another account. */
const isNotFound = (error: unknown) => error instanceof ApiProblem && error.status === 404;

/**
 * WEB alpha: sign in, then Home (libraries, search and rails), then a library, an item's details, and play. Plain layouts on the existing
 * tokens: the real screens' look waits for the visual direction (DS-005).
 */
export function App(props: { mode: DSMode; deps: AppDeps; theme?: ThemeKeeper | undefined }): JSX.Element {
  // Read once: the app talks to one server for as long as it runs.
  const deps = untrack(() => props.deps);
  const server = new SessionKeeper({
    origin: deps.origin,
    fetch: deps.fetch,
    storage: deps.storage,
    locks: deps.locks,
    now: deps.now,
    setTimer: deps.setTimer,
    onEnded: (reason, scope) => ended(reason, scope),
    onSharedComputer: () => sharedComputer(),
  });
  // Whether this browser is signed in lives in a cookie script can't read, so every start asks the server.
  const [screen, setScreen] = createSignal<Screen>({ name: 'restoring' });
  const [error, setError] = createSignal<string>();
  const [busy, setBusy] = createSignal<string>();
  const cache = untrack(() => props.deps.cache) ?? Promise.resolve(noCache);
  // On a shared computer, saved answers live only in this tab's memory, and go at a reload (WEB-105).
  const inMemory = memoryCache();
  // Cache-first reads for whoever is signed in. Replaced at each sign-in, and forgotten at sign-out.
  let reads: CachedReads | undefined;
  // Whether `reads` saves to the cache on disk (`cache`) rather than to `inMemory`.
  let readsOnDisk = false;
  // The last profile chosen in this browser (WEB-036).
  const memory = new ProfileMemory(deps.memory);
  // The profile this device is bound to, for "Watching as" and the switch form.
  const [profile, setProfile] = createSignal<Profile>();
  // DS-005: the appearance the profile chose in Settings (kept on the server with its settings). Read when a
  // profile is chosen and when another device saves; with no profile, the device's own light and contrast
  // settings decide. Without a keeper (most tests), nothing is read.
  const theme = untrack(() => props.theme);
  const readAppearance = async (profileId: string) => {
    if (!theme) return;
    try {
      const answer = await server.client.GET('/api/v1/profiles/{profile_id}/settings', { params: { path: { profile_id: profileId } } });
      const doc = answer.data as Record<string, unknown> | undefined;
      // Only if it's still this profile's turn: a switch while this was being read wins.
      if (doc && profile()?.id === profileId) theme.choose(readThemeChoice(doc['appearance']));
    } catch {
      // Unreachable: keep drawing as now. The next profile change or save reads again.
    }
  };
  createEffect(
    on(
      () => profile()?.id,
      (id) => {
        if (id) void readAppearance(id);
        else theme?.choose('auto');
      },
    ),
  );
  // What the server says this sign-in may do here, read with the profile. Only hides what it would refuse.
  const [permissions, setPermissions] = createSignal<readonly string[]>([]);
  const mayOverview = () => permissions().includes(MANAGE_PLAYBACK);
  const mayServer = () => permissions().includes(MANAGE_SERVER);
  const mayPairing = () => permissions().includes(MANAGE_DEVICES);
  const mayApprove = () => permissions().includes(APPROVE_DEVICES);
  const mayManageLibraries = () => permissions().includes(MANAGE_LIBRARIES);
  // A child's profile never manages profiles, whatever the account may do (the server says so too).
  const mayManageProfiles = () => !profile()?.is_child && (permissions().includes(MANAGE_OWN_PROFILES) || permissions().includes(MANAGE_USERS));
  // Whether the profile is outside its viewing hours now, by the session's word or a refused read (SRV-037).
  const [outsideNow, setOutsideNow] = createSignal(false);
  // A PIN being asked for, in the PIN dialog on top of the screen.
  const [pinAsk, setPinAsk] = createSignal<PinAsk>();
  // Locks the server reported, by the profile whose PIN is locked, so a dialog opened again still says so.
  const pinLocks = new Map<string, number | true>();
  // The way back from a child's profile, kept in this tab too (always) and on disk unless it's a shared computer.
  let returnTo: { userId: string; profileId: string } | undefined;
  // The page's <main>, to move focus to the new screen's heading after a switch.
  let mainEl: HTMLElement | undefined;
  // Opened at the address a TV shows: the pairing page comes first, once, after whatever sign-in it takes.
  let landing = deps.link;
  // Home's rails for that profile (WEB-032). Cleared at the next sign-in or profile change (startReads).
  const [rails, setRails] = createSignal<HomeRails>();
  // A sign-in waiting for a profile to be picked. Holds the password; see Entry.
  let entry: Entry | undefined;
  // Live updates (WEB-012): this tab's place in the device's one event connection, and the scans it hears of.
  let live: LiveTabs | undefined;
  // The latest word on each library's scan, by library.
  const [scans, setScans] = createSignal<ReadonlyMap<string, ScanEvent>>(new Map());
  // Library names seen on Home or read for a scan, for the scan lines.
  const [libraryNames, setLibraryNames] = createSignal<ReadonlyMap<string, string>>(new Map());
  const nameLibrary = (id: string, name: string) => setLibraryNames((all) => (all.get(id) === name ? all : new Map(all).set(id, name)));
  // Libraries this browser didn't know when their scan began, or added here: their scan is "Adding", not
  // "Checking". Once that scan ends the library is known, so a later one is "Checking".
  const newLibraries = new Set<string>();
  // Libraries whose name has been asked for, so a scan's every event doesn't ask again.
  const askedNames = new Set<string>();
  // On Manage libraries each library shows its own scan line, so the general one stays quiet there.
  const scanLines = createMemo(() =>
    screen().name === 'libraries' ? [] : [...scans().values()].map((scan) => scanLine(libraryNames().get(scan.libraryId), scan, scan.adding)),
  );
  /** One library's scan line, for Manage libraries, while there is one to show. */
  const scanLineFor = (libraryId: string, name: string) => {
    const scan = scans().get(libraryId);
    return scan ? scanLine(name, scan, scan.adding) : undefined;
  };
  // The open Manage libraries screen's ear for library events.
  const libraryListeners = new Set<(note: LibraryNote) => void>();
  const onLibraryEvent = (fn: (note: LibraryNote) => void) => {
    libraryListeners.add(fn);
    return () => void libraryListeners.delete(fn);
  };
  // Whether this tab hears the event channel now (WEB-012): the overview reads on a timer only while it doesn't.
  const [liveOpen, setLiveOpen] = createSignal(false);
  // The open overview's ear for session events.
  const sessionListeners = new Set<(event: SessionEvent) => void>();
  const onSessionEvent = (fn: (event: SessionEvent) => void) => {
    sessionListeners.add(fn);
    return () => void sessionListeners.delete(fn);
  };
  // The open health card's ear for `server.health_changed` (SRV-048).
  const healthListeners = new Set<(event: HealthEvent) => void>();
  const onHealthEvent = (fn: (event: HealthEvent) => void) => {
    healthListeners.add(fn);
    return () => void healthListeners.delete(fn);
  };
  // A polite line after a library is added, until the next move.
  const [notice, setNotice] = createSignal<string>();
  // Said by a screen reader after a profile switch, in a live region that is always on the page (WEB-036).
  const [announce, setAnnounce] = createSignal('');
  // Counts moves between screens, so a late answer for a screen already left doesn't pull the user back.
  let moves = 0;
  const go = (next: Screen) => {
    moves++;
    setNotice(undefined);
    setScreen(next);
  };

  /**
   * Shows a list from the cache at once, if it has one, then the server's. `place` makes the screen
   * for a value; `done` is false for part of an answer still arriving page by page, which `fetchFresh`
   * passes to `partial`. A part is shown only while nothing saved is on screen: a saved full list beats
   * the first page of a fresh one. Only the move that asked may change the screen.
   */
  const cacheFirst = async <T,>(key: string, fetchFresh: (partial: (value: T) => void) => Promise<T>, place: (value: T, done: boolean) => Screen) => {
    const move = ++moves;
    let savedShown = false;
    const show = (value: T, from: From) => {
      if (move !== moves) return;
      setScreen(place(value, true));
      if (from === 'cache') {
        savedShown = true;
        setBusy('Showing what was saved. Checking the server for changes…');
      }
    };
    const partial = (value: T) => {
      if (move !== moves || savedShown) return;
      setScreen(place(value, false));
      // The screen says how far it has got; the general "Loading…" adds nothing.
      setBusy(undefined);
    };
    const fresh = () => fetchFresh(partial);
    if (!reads) {
      show(await fresh(), 'network');
      return;
    }
    await reads.read(key, fresh, show);
  };

  const run = async (label: string, task: () => Promise<void>) => {
    setError(undefined);
    setNotice(undefined);
    setBusy(label);
    try {
      await task();
    } catch (e) {
      if (isOutsideHours(e)) {
        // The profile's viewing hours ended (SRV-037): the calm screen, not an error.
        setOutsideNow(true);
        go({ name: 'outside' });
        return;
      }
      // A sign-in that ended mid-task has already said so on the form; the failed call adds nothing.
      if (!(screen().name === 'sign-in' && endedNow)) setError(sayError(e));
    } finally {
      setBusy(undefined);
    }
  };

  // Set while the form shows why a sign-in ended, so that message stays until the next action.
  let endedNow = false;

  /**
   * Deletes a scope's saved answers when no CachedReads holds it. With no scope, as when a reload finds
   * the sign-in ended and nobody knows whose it was, every saved answer goes.
   */
  const forgetScope = async (scope: CacheScope | undefined) => {
    if (scope) await new CachedReads(await cache, scope).forget();
    else await (await cache).clearAll();
    await inMemory.clearAll();
  };

  /**
   * The server says this is a shared-computer sign-in, at sign-in or at any refresh, including the one that
   * picks it up after a reload (WEB-105). Nothing of it may stay on disk: every saved answer is deleted,
   * reads move to memory, and no profile is remembered here.
   */
  const sharedComputer = () => {
    memory.forget();
    const scope = server.scope;
    if (reads && readsOnDisk && scope) {
      const leaving = reads;
      reads = new CachedReads(inMemory, scope);
      readsOnDisk = false;
      void leaving.forget();
    }
    void cache.then((store) => store.clearAll());
  };

  /** The device was revoked, or its refresh token stopped working: back to the form, cache deleted. */
  const ended = (reason: EndReason, scope: CacheScope | undefined) => {
    stopLive();
    const leaving = reads;
    reads = undefined;
    entry = undefined;
    forgetProfileState();
    go({ name: 'sign-in' });
    endedNow = true;
    setError(endedMessage(reason));
    void (leaving ? leaving.forget() : forgetScope(scope));
  };

  /**
   * Cache-first reads for the profile this device is bound to now. Saved answers are kept apart by
   * server, account and profile, and those of a profile being left are deleted (WEB-036), so a profile
   * never reads another's, not even a child switched to from a grown-up.
   */
  const startReads = async (): Promise<Who> => {
    const who = await whoAmI(server.client);
    server.setScope(who.scope);
    const leaving = reads;
    // Asked after the sign-in or refresh that answered who this is, so it's the server's word.
    const onDisk = server.sharedComputer !== true;
    const next = new CachedReads(onDisk ? await cache : inMemory, who.scope);
    reads = next;
    readsOnDisk = onDisk;
    setProfile(who.profile);
    setPermissions(who.permissions);
    setOutsideNow(who.outsideTimeWindow);
    // A new profile, or the first sign-in since one ended: no rails of anyone else's stay on screen.
    if (!leaving || leaving.scope !== next.scope) setRails(undefined);
    if (leaving && leaving.scope !== next.scope) await leaving.forget();
    return who;
  };

  /** Everything about the profile signed in here, forgotten when the sign-in goes. */
  const forgetProfileState = () => {
    setProfile(undefined);
    setPermissions([]);
    setOutsideNow(false);
    setPinAsk(undefined);
    pinLocks.clear();
    returnTo = undefined;
    setAnnounce('');
  };

  /** The way back from a child's profile on this account, if this browser knows it. */
  const returnFor = (userId: string) => (returnTo?.userId === userId ? returnTo.profileId : undefined) ?? memory.recallReturn(userId);

  /** Keeps the way back from a child's profile: in the tab, and on disk unless this is a shared computer. */
  const keepReturn = (userId: string, profileId: string) => {
    returnTo = { userId, profileId };
    if (server.sharedComputer !== true) memory.rememberReturn(userId, profileId);
  };

  /** Moves focus to the new screen's main heading, so a screen reader says where it is now. */
  const focusHeading = () => {
    const heading = mainEl?.querySelector<HTMLElement>('h1');
    if (!heading) return;
    if (!heading.hasAttribute('tabindex')) heading.tabIndex = -1;
    heading.focus();
  };

  /**
   * Signs in, then asks who's watching when GP-3 says to. Straight to the profile remembered for this
   * name, unless switching or on a shared computer. A remembered profile the server no longer has is
   * forgotten, and the sign-in tried once more without it.
   */
  const enter = async (asked: Entry, password: string): Promise<void> => {
    const remembered = asked.switching || asked.shared ? undefined : memory.recall(asked.username);
    let tokens;
    try {
      tokens = await server.signIn(asked.username, password, asked.shared, remembered);
    } catch (error) {
      if (!remembered || !isNotFound(error)) throw error;
      memory.forget();
      return enter(asked, password);
    }
    // From here on the server's word on whether this computer is shared, not the box on the form.
    const next: Entry = { ...asked, shared: server.sharedComputer ?? asked.shared };
    const who = await startReads();
    const profiles = await listProfiles(server.client, who.scope.userId);
    if (shouldAsk(profiles.length, { switching: next.switching, shared: next.shared, remembered: remembered !== undefined })) {
      entry = next;
      const last = next.shared ? undefined : memory.recallFor(who.scope.userId)?.profileId;
      go({
        name: 'profiles',
        profiles,
        currentId: tokens.profile_id,
        focusId: focusFirst(profiles, [next.focusId, last, tokens.profile_id]),
        lastId: next.focusId ?? last,
        mode: next.switching ? 'switch' : 'sign-in',
      });
      return;
    }
    await chosen(next, who);
  };

  /**
   * The picker's choice. The profile the device is on needs nothing. Another moves the device with the
   * profile switch route (SRV-037): a grown-up's with a PIN asks for that PIN first, and a child's or one
   * with no PIN goes at once.
   */
  const pick = (target: Profile, s: Extract<Screen, { name: 'profiles' }>) => {
    const current = s.profiles.find((p) => p.id === s.currentId) ?? profile();
    if (target.id === s.currentId) {
      // The device is on it already: that's the choice, remembered as any other is (after leaving a kids
      // profile, the device is on the way back, and this is where the next sign-in goes).
      const signingIn = entry ?? { username: memory.recallFor(target.user_id)?.username ?? '', shared: server.sharedComputer !== false, switching: true };
      void run('Loading…', async () => chosen(signingIn, await startReads()));
      return;
    }
    const need = pinNeeded(current, target);
    if (need === 'blocked') {
      go({ name: 'leave-blocked' });
      return;
    }
    if (need !== 'none') {
      const owner = need === 'leave' ? current! : target;
      setPinAsk({ purpose: need, owner, targetId: target.id, from: current, then: 'home' });
      return;
    }
    void run('Switching profile…', async () => {
      const outcome = await switchProfile(server.client, target.id);
      if (outcome.ok) return afterSwitch(current, 'home');
      // The server's rules changed under the picker: a PIN was set meanwhile, or the profile went.
      if (outcome.why === 'wrong') setPinAsk({ purpose: 'enter', owner: { ...target, has_pin: true }, targetId: target.id, from: current, then: 'home' });
      else if (outcome.why === 'blocked') go({ name: 'leave-blocked' });
      else setError(outcome.why === 'gone' ? "That profile isn't on this account any more. Choose again." : 'Too many tries just now. Wait a little, then try again.');
    });
  };

  /**
   * The device is on another profile now (SRV-037): its tokens name the new one from the next request.
   * Nothing of the profile left stays on screen: a plain "Switching" card shows while the new profile's
   * data is read, the event channel starts again for it, its saved answers are deleted, and every screen
   * reads again. Focus goes to the new screen's heading.
   */
  const afterSwitch = async (from: Profile | undefined, then: 'home' | 'picker') => {
    stopLive();
    go({ name: 'switching' });
    const who = await startReads();
    const userId = who.scope.userId;
    // Into a child's profile from a grown-up's: the way back is that grown-up's profile.
    if (who.profile.is_child && from && !from.is_child) keepReturn(userId, from.id);
    if (then === 'picker') {
      const profiles = await listProfiles(server.client, userId);
      go({ name: 'profiles', profiles, currentId: who.profile.id, focusId: from?.id ?? who.profile.id, lastId: from?.id, mode: 'switch' });
      return;
    }
    const username = entry?.username || memory.recallFor(userId)?.username || '';
    await chosen({ username, shared: entry?.shared ?? server.sharedComputer !== false, switching: true }, who);
    setAnnounce(`Switched to ${who.profile.name}'s profile.`);
    queueMicrotask(focusHeading);
  };

  /** A profile is chosen: remember the choice (not on a shared computer, nor without a name), show Home. */
  const chosen = async (done: Entry, who: Who) => {
    entry = undefined;
    if (done.shared) memory.forget();
    else if (done.username) memory.remember({ username: done.username, userId: who.scope.userId, profileId: who.scope.profileId });
    await showFirst();
  };

  const onSignIn = (event: SubmitEvent) => {
    event.preventDefault();
    endedNow = false;
    const form = new FormData(event.currentTarget as HTMLFormElement);
    void run('Signing in…', () =>
      enter(
        {
          username: String(form.get('username') ?? ''),
          shared: form.get('shared') === 'on',
          switching: false,
        },
        String(form.get('password') ?? ''),
      ),
    );
  };

  /**
   * Switch profile (WEB-036, SRV-037). From a grown-up's profile: the picker, where a profile with a PIN
   * asks for it. From a child's: that profile's PIN, and then the picker, since only a grown-up's profile
   * may see the others (GP-3: "the picker is not reachable without the PIN"). A child's profile with no
   * PIN, or one this browser doesn't know the way back from, takes the account password instead.
   */
  const onSwitch = () => {
    const current = profile();
    const scope = server.scope;
    if (!current || !scope) return;
    if (current.is_child) {
      if (!current.has_pin) {
        go({ name: 'leave-blocked' });
        return;
      }
      const back = returnFor(scope.userId);
      if (!back) {
        usePassword();
        return;
      }
      setPinAsk({ purpose: 'leave', owner: current, targetId: back, from: current, then: 'picker' });
      return;
    }
    void run('Loading profiles…', async () => {
      const profiles = await listProfiles(server.client, scope.userId);
      go({ name: 'profiles', profiles, currentId: current.id, focusId: current.id, lastId: current.id, mode: 'switch' });
    });
  };

  /** The PIN dialog's answer: the switch it was asked for, with this PIN. On success, on to the next screen. */
  const submitPin = async (ask: PinAsk, pin: string): Promise<SwitchOutcome> => {
    const outcome = await switchProfile(server.client, ask.targetId, pin);
    if (outcome.ok) {
      pinLocks.delete(ask.owner.id);
      setPinAsk(undefined);
      void run('Switching profile…', () => afterSwitch(ask.from, ask.then));
    } else if (outcome.why === 'gone' && ask.purpose === 'leave') {
      // The way back went: forget it, so the password is offered next time.
      returnTo = undefined;
      memory.forgetReturn();
    }
    return outcome;
  };

  /** The account password, the way out of a child's profile when its PIN can't be used. */
  const usePassword = () => {
    setPinAsk(undefined);
    const scope = server.scope;
    const known = scope ? memory.recallFor(scope.userId)?.username : undefined;
    go({ name: 'confirm', username: known ?? '', child: profile()?.is_child ?? false });
  };

  /** Back from a profile screen to what the profile can see: Home, or the outside-hours screen. */
  const backToProfile = () => {
    if (outsideNow()) go({ name: 'outside' });
    else backHome();
  };

  /** "Check again" on the outside-hours screen: the session says whether the hours have opened. */
  const checkHours = () =>
    void run('Checking…', async () => {
      const who = await startReads();
      if (who.outsideTimeWindow) return;
      await showHome();
      queueMicrotask(focusHeading);
    });

  const onConfirm = (event: SubmitEvent) => {
    event.preventDefault();
    const form = new FormData(event.currentTarget as HTMLFormElement);
    const scope = server.scope;
    // Kept as it was chosen at sign-in: the server says so in every answer, even after a reload. Only an
    // older server that doesn't leaves a guess: a remembered profile (only kept when it wasn't a shared
    // computer) decides, and with none the safer choice is made.
    const shared = server.sharedComputer ?? !(scope && memory.recallFor(scope.userId));
    void run('Checking…', () =>
      enter(
        {
          username: String(form.get('username') ?? ''),
          shared,
          switching: true,
          focusId: scope?.profileId,
        },
        String(form.get('password') ?? ''),
      ),
    );
  };

  /** At start, and after a reload: picks up this browser's sign-in from its cookie, or shows the form. */
  const restore = () =>
    void run('Checking your sign-in…', async () => {
      const outcome = await server.resume();
      if (outcome.result === 'none') {
        go({ name: 'sign-in' });
        return;
      }
      if (outcome.result === 'ended') {
        ended(outcome.reason, undefined);
        return;
      }
      await startReads();
      await showFirst();
    });

  onMount(() => {
    if (untrack(screen).name === 'restoring') restore();
  });

  /**
   * Home: the libraries and the rails, each cache-first. Rails asked for by a profile since left never
   * land here: its reads were forgotten when it was left, and forgotten reads show nothing.
   */
  const showHome = async () => {
    startLive();
    const railsRead = reads ? reads.read('home', () => getHome(server.client), (value) => setRails(value)) : Promise.resolve(undefined);
    // Handled by Promise.all below; this stops it counting as unhandled while the libraries load.
    railsRead.catch(() => {});
    await Promise.all([cacheFirst('libraries', () => listLibraries(server.client), (libraries): Screen => {
        for (const l of libraries) nameLibrary(l.id, l.name);
        return { name: 'home', libraries };
      }), railsRead]);
  };

  const backHome = () => void run('Loading…', showHome);

  /**
   * The first screen after a sign-in or a switch: the pairing page when the app was opened at a TV's
   * address, the outside-hours screen when the profile is outside its hours (SRV-037), else Home.
   */
  const showFirst = async () => {
    const link = landing;
    landing = undefined;
    if (link) openLink(link.code);
    else if (outsideNow()) {
      startLive();
      go({ name: 'outside' });
    } else await showHome();
  };

  /** The page for typing a TV's code (WEB-039). It reads nothing until a code is typed, or given in the address. */
  const openLink = (code: string | undefined) => {
    setError(undefined);
    go({ name: 'link', code });
  };

  /** Leaves the pairing page for Home, and drops `/link` from the address. */
  const leaveLink = () => {
    deps.leftLink?.();
    backHome();
  };

  /**
   * A library's films and shows, through the items route that every profile may read (WEB-033). A long
   * one shows its first page at once, and grows as the rest arrives.
   */
  const openLibrary = (library: Library) =>
    void run('Loading…', () =>
      cacheFirst<Item[]>(
        `items:${library.id}`,
        (partial) => listItems(server.client, library.id, undefined, partial),
        (items, done): Screen => ({ name: 'library', library, items, loading: !done }),
      ),
    );

  /** An item and a show's seasons or a season's episodes, as its page shows them. */
  const fetchItemPage = async (id: string): Promise<ItemPage> => {
    const detail = await getItem(server.client, id);
    const childItems = detail.kind === 'show' || detail.kind === 'season' ? await listItems(server.client, detail.library_id, detail.id) : [];
    return { detail, childItems };
  };

  /** An item's page, with a show's seasons or a season's episodes (WEB-034). */
  const openItem = (item: Pick<Item, 'id'>, back: Back) =>
    void run('Loading…', () =>
      cacheFirst(
        `item:${item.id}`,
        () => fetchItemPage(item.id),
        (page): Screen => ({ name: 'item', ...page, back }),
      ),
    );

  /** How to come back to a screen, for the next screen's Back button. */
  const backFrom = (s: Screen): Back => {
    if (s.name === 'library') return { label: `Back to ${s.library.name}`, go: () => openLibrary(s.library) };
    if (s.name === 'item') return { label: `Back to ${itemName(s.detail)}`, go: () => openItem(s.detail, s.back) };
    return { label: 'Back to Home', go: backHome };
  };

  const onItem = (item: Item) => openItem(item, backFrom(screen()));

  /**
   * A fix applied on an item's page (WEB-080). The server's `library.items_changed` reads the page, the
   * library and Home again; this asks too, in the same gathered read, so the page is right even with the
   * event channel closed. The page stays mounted, so focus stays on Fix match. If this item went (its last
   * file moved, and it had no watch history), its page is gone: the item the file moved to opens instead.
   */
  const onFixed = (s: Extract<Screen, { name: 'item' }>, result: FixMatchResult, said: string) => {
    const self = result.items.find((i) => i.id === s.detail.id);
    const target = result.moved_files[0]?.to_item_id;
    if (self?.outcome === 'removed' && target) {
      void run('Loading…', async () => {
        await cacheFirst(`item:${target}`, () => fetchItemPage(target), (page): Screen => ({ name: 'item', ...page, back: s.back }));
        setNotice(said);
      });
      return;
    }
    setNotice(said);
    refreshSoon(true, true);
  };

  /** The admin overview (WEB-076). It reads its own data while it's open, when session events say to. */
  const openOverview = () => {
    setError(undefined);
    go({ name: 'overview' });
  };

  /** "Add a library" (WEB-072), opened from Manage libraries. */
  const openAddLibrary = () => {
    setError(undefined);
    go({ name: 'add-library' });
  };

  /** "Manage libraries" (WEB-072). It reads its own list while it's open. */
  const openLibraries = () => {
    setError(undefined);
    go({ name: 'libraries' });
  };

  /** A library was added: Home, where its first scan's items show as they're found (SRV-044). */
  const onLibraryAdded = (library: Library) => {
    newLibraries.add(library.id);
    nameLibrary(library.id, library.name);
    void run('Loading…', async () => {
      await showHome();
      setNotice(`Added ${library.name}. Its films and shows appear here as the server finds them.`);
    });
  };

  /** The profile's own settings (WEB-037). */
  const openSettings = () => {
    setError(undefined);
    go({ name: 'settings' });
  };

  /** Profiles and PINs (WEB-036). It reads its own list. */
  const openProfileAdmin = () => {
    setError(undefined);
    go({ name: 'profile-admin' });
  };

  /** The devices asking to join (WEB-039). It reads its own list, again at each change the channel reports. */
  const openPairing = () => {
    setError(undefined);
    go({ name: 'pairing' });
  };

  const onSignOut = () =>
    void run('Signing out…', async () => {
      stopLive();
      const leaving = reads;
      reads = undefined;
      entry = undefined;
      forgetProfileState();
      // Nobody is remembered after signing out, nor the way back from a child's profile.
      memory.forget();
      go({ name: 'sign-in' });
      // Revokes this device on the server, and forgets the tokens here.
      await server.signOut();
      // Nothing of this account stays in the browser.
      await leaving?.forget();
    });

  // ---- Live updates (WEB-012) ----
  //
  // Events are hints: each one only says what to fetch again. Reads go through `reads` like any other, so
  // they're saved where every read is saved, which on a shared computer is this tab's memory only, never
  // IndexedDB (WEB-105). Fetches started by events are gathered for a moment, so a burst of events costs
  // one fetch of each thing on screen.
  const timer =
    deps.setTimer ??
    ((fn: () => void, ms: number) => {
      const id = setTimeout(fn, ms);
      return () => clearTimeout(id);
    });
  const pending = { rails: false, screen: false };
  let cancelRefresh: (() => void) | undefined;
  let refreshing = false;
  const scanTimers = new Map<string, () => void>();
  // Counts reconnections of the event channel, so the overview reads its list at once after a gap.
  const [resyncs, setResyncs] = createSignal(0);
  // Counts `pairing.queue_changed` events, so the open queue reads its list again.
  const [pairingChanges, setPairingChanges] = createSignal(0);
  // Counts saves of this profile's settings on another device or in another tab, so open Settings reads again (WEB-037).
  const [settingsChanges, setSettingsChanges] = createSignal(0);

  /** Starts this tab's part in the event connection for the device signed in now, once per device. */
  function startLive() {
    const liveDeps = deps.live;
    const deviceId = server.deviceId;
    if (!liveDeps || !deviceId || live?.deviceId === deviceId) return;
    stopLive();
    const tabs: LiveTabs = new LiveTabs({
      deviceId,
      locks: deps.locks,
      broadcast: liveDeps.broadcast?.(),
      lead: (say, takingOver) => {
        const channel = new EventChannel({
          ticketUrl: () => eventTicketUrl(server.client, server.origin),
          open: (url) => liveDeps.openSocket(url),
          onEvent: (event) => say({ kind: 'event', event }),
          onSignedOut: () => say({ kind: 'signed-out' }),
          onResync: () => say({ kind: 'resync' }),
          onOpenChange: (open) => say({ kind: 'open', open }),
          resyncFirst: takingOver,
          setTimer: timer,
          ...(liveDeps.random ? { random: liveDeps.random } : {}),
          ...(deps.now ? { now: deps.now } : {}),
        });
        channel.start();
        const cancelWake = liveDeps.onWake?.(() => channel.wake());
        return {
          stop: () => {
            cancelWake?.();
            channel.stop();
          },
        };
      },
      // Only for the sign-in it was started for: a profile switch makes a new device, and the old one's
      // goodbye must not end the new sign-in.
      onMessage: (message) => {
        if (live === tabs && server.deviceId === tabs.deviceId) heard(message);
      },
    });
    live = tabs;
    tabs.start();
  }

  /** Leaves the event connection (handing it to another tab, if one is open) and forgets what it said. */
  function stopLive() {
    live?.stop();
    live = undefined;
    cancelRefresh?.();
    cancelRefresh = undefined;
    pending.rails = pending.screen = false;
    for (const cancel of scanTimers.values()) cancel();
    scanTimers.clear();
    setScans(new Map());
    setLiveOpen(false);
  }

  const heard = (message: LiveMessage) => {
    if (message.kind === 'signed-out') {
      // Back to the form with "signed out, perhaps from another device", as a refused call does.
      server.endedByServer();
      return;
    }
    if (message.kind === 'open') {
      setLiveOpen(message.open);
      return;
    }
    // A tab that joined after the leader's connection opened hears of it first through an event.
    setLiveOpen(true);
    if (message.kind === 'resync') {
      setResyncs((n) => n + 1);
      refreshSoon(true, true);
      return;
    }
    onEvent(message.event);
  };

  const onEvent = (event: LiveEvent) => {
    const now = screen();
    switch (event.type) {
      case 'watch_state.changed':
        // The server sends only this profile's; anything else is ignored all the same.
        if (event.profileId !== server.scope?.profileId) return;
        refreshSoon(true, now.name === 'item');
        return;
      case 'library.changed': {
        // Made, renamed, retyped, given or relieved of a folder, or deleted (SRV-040): Home's libraries and
        // rails, and that library if it's on screen, are read again.
        for (const fn of libraryListeners) fn({ libraryId: event.libraryId, kind: 'changed' });
        const onScreen = now.name === 'home' || (now.name === 'library' && now.library.id === event.libraryId);
        refreshSoon(true, onScreen);
        return;
      }
      case 'library.items_changed': {
        for (const fn of libraryListeners) fn({ libraryId: event.libraryId, kind: 'items' });
        const touched = new Set(event.items.flatMap((i) => (i.parentId ? [i.id, i.parentId] : [i.id])));
        const onScreen = (now.name === 'library' && now.library.id === event.libraryId) || (now.name === 'item' && touched.has(now.detail.id));
        refreshSoon(true, onScreen);
        return;
      }
      case 'library.scan_progressed': {
        for (const fn of libraryListeners) fn({ libraryId: event.libraryId, kind: 'scan', ended: event.state !== 'running' });
        // A library this browser hasn't listed: it's new, and its name is read once.
        if (!libraryNames().has(event.libraryId)) {
          newLibraries.add(event.libraryId);
          if (!askedNames.has(event.libraryId)) {
            askedNames.add(event.libraryId);
            void libraryName(server.client, event.libraryId).then((name) => {
              if (name) nameLibrary(event.libraryId, name);
            });
          }
        }
        setScans((all) => new Map(all).set(event.libraryId, { ...event, adding: newLibraries.has(event.libraryId) }));
        if (event.state !== 'running') newLibraries.delete(event.libraryId);
        scanTimers.get(event.libraryId)?.();
        scanTimers.delete(event.libraryId);
        if (event.state !== 'running') {
          scanTimers.set(
            event.libraryId,
            timer(() => {
              scanTimers.delete(event.libraryId);
              setScans((all) => {
                const left = new Map(all);
                left.delete(event.libraryId);
                return left;
              });
            }, SCAN_DONE_SHOW_MS),
          );
        }
        return;
      }
      case 'pairing.queue_changed':
        // Only accounts that manage devices get it; only the open queue acts on it.
        setPairingChanges((n) => n + 1);
        return;
      case 'playback.session_changed':
        // Only accounts that may see the session get it; only the open overview acts on it.
        for (const fn of sessionListeners) fn(event);
        return;
      case 'profile.settings_changed':
        // Saved elsewhere (SRV-294). Open Settings reads them again, and the appearance is read again (DS-005).
        if (event.profileId === server.scope?.profileId) {
          setSettingsChanges((n) => n + 1);
          void readAppearance(event.profileId);
        }
        return;
      case 'server.health_changed':
        // Only accounts that manage the server get it; only the open health card acts on it, by reading again.
        for (const fn of healthListeners) fn(event);
        return;
      default:
        return;
    }
  };

  /** Fetches Home's rails and/or the screen on show again, shortly, once for however many events ask. */
  const refreshSoon = (rails: boolean, onScreen: boolean) => {
    pending.rails ||= rails;
    pending.screen ||= onScreen;
    if (cancelRefresh || refreshing || !(pending.rails || pending.screen)) return;
    cancelRefresh = timer(() => {
      cancelRefresh = undefined;
      void refreshNow();
    }, LIVE_REFRESH_DELAY_MS);
  };

  const refreshNow = async () => {
    const { rails: doRails, screen: doScreen } = pending;
    pending.rails = pending.screen = false;
    refreshing = true;
    try {
      await Promise.all([doRails ? refreshRails() : undefined, doScreen ? refreshScreen() : undefined]);
    } catch {
      // A hint that couldn't be acted on: the screen keeps what it has, and the next read catches up.
    } finally {
      refreshing = false;
      if (live) refreshSoon(false, false);
    }
  };

  /** Home's rails again, for whoever is signed in now. Saved like any read; shown only if still theirs. */
  const refreshRails = async () => {
    const r = reads;
    if (!r) return;
    await r.read('home', () => getHome(server.client), (value, from) => {
      if (from === 'network' && reads === r) setRails(value);
    });
  };

  /** The library or item on screen again, without leaving it or moving focus. Dropped if the user moved on. */
  const refreshScreen = async () => {
    const r = reads;
    const shown = screen();
    const move = moves;
    if (!r) return;
    const still = () => reads === r && moves === move;
    if (shown.name === 'home') {
      // Home's list of libraries: one added, renamed or deleted elsewhere shows here without a reload.
      await r.read('libraries', () => listLibraries(server.client), (libraries, from) => {
        const now = untrack(screen);
        if (from !== 'network' || !still() || now.name !== 'home') return;
        for (const l of libraries) nameLibrary(l.id, l.name);
        setScreen({ ...now, libraries });
      });
    } else if (shown.name === 'library') {
      const id = shown.library.id;
      await r.read(`items:${id}`, () => listItems(server.client, id), (items, from) => {
        const now = untrack(screen);
        if (from === 'network' && still() && now.name === 'library' && now.library.id === id) setScreen({ ...now, items, loading: false });
      });
    } else if (shown.name === 'item') {
      const id = shown.detail.id;
      await r.read(`item:${id}`, () => fetchItemPage(id), (page, from) => {
        const now = untrack(screen);
        if (from === 'network' && still() && now.name === 'item' && now.detail.id === id) setScreen({ ...now, ...page });
      });
    }
  };

  onCleanup(stopLive);
  // WEB-016 and WEB-017: the arrows on every screen, and focus never left on nothing.
  onCleanup(startFocus());

  return (
    <main class="app" data-mode-form={props.mode.form} ref={(el) => (mainEl = el)}>
      <Show when={busy()}>
        <p class="app__status" role="status">
          {busy()}
        </p>
      </Show>
      <Show when={error()}>
        <p class="app__error" role="alert">
          {error()}
        </p>
      </Show>
      {/* Whose profile it is after a switch (WEB-036), read out while focus goes to the new screen's heading. */}
      <p class="app__visually-hidden" aria-live="polite" data-testid="switch-announcement">
        {announce()}
      </p>
      {/* Scan progress, for admins: the server sends it only to accounts that may see background work. */}
      <div class="app__scans" aria-live="polite" aria-label="Library scans">
        <For each={scanLines()}>{(line) => <p class="app__body">{line}</p>}</For>
      </div>
      <Show when={notice()}>
        <p class="app__status" role="status">
          {notice()}
        </p>
      </Show>
      <Show when={!['sign-in', 'restoring', 'switching'].includes(screen().name)}>
        <nav class="app__bar" aria-label="Account">
          {/* One field per profile: switching profile starts an empty one, with nothing of the last profile's. */}
          <Show when={!NO_SEARCH.includes(screen().name) && profile()?.id} keyed>
            <Suspense>
              <Search client={server.client} onOpen={onItem} online={() => globalThis.navigator?.onLine ?? true} setTimer={timer} />
            </Suspense>
          </Show>
          <Show when={mayOverview() && ![...NO_LINKS, 'overview'].includes(screen().name)}>
            <button class="app__back" type="button" onClick={openOverview}>
              Server overview
            </button>
          </Show>
          <Show when={mayManageLibraries() && ![...NO_LINKS, 'libraries'].includes(screen().name)}>
            <button class="app__back" type="button" onClick={openLibraries}>
              Manage libraries
            </button>
          </Show>
          <Show when={mayPairing() && ![...NO_LINKS, 'pairing'].includes(screen().name)}>
            <button class="app__back" type="button" onClick={openPairing}>
              Devices asking to join
            </button>
          </Show>
          <Show when={mayApprove() && ![...NO_LINKS, 'link'].includes(screen().name)}>
            <button class="app__back" type="button" onClick={() => openLink(undefined)}>
              Pair a device
            </button>
          </Show>
          <Show when={mayManageProfiles() && ![...NO_LINKS, 'profile-admin'].includes(screen().name)}>
            <button class="app__back" type="button" onClick={openProfileAdmin}>
              Profiles and PINs
            </button>
          </Show>
          <Show when={profile() && ![...NO_LINKS, 'settings'].includes(screen().name)}>
            <button class="app__back" type="button" onClick={openSettings}>
              Settings
            </button>
          </Show>
          <Show when={profile() && !NO_LINKS.includes(screen().name) && profile()}>
            {(current) => (
              <>
                <span class="app__body">Watching as {current().name}</span>
                <button class="app__back" type="button" onClick={onSwitch}>
                  Switch profile
                </button>
              </>
            )}
          </Show>
          <button class="app__back" type="button" onClick={onSignOut}>
            Sign out
          </button>
        </nav>
      </Show>

      <Switch>
        <Match when={screen().name === 'restoring'}>
          <section class="app__card" aria-labelledby="restoring-heading">
            <h1 class="app__title" id="restoring-heading">
              Checking your sign-in
            </h1>
            <Show when={!busy()}>
              <button class="app__button" type="button" onClick={restore}>
                Try again
              </button>
            </Show>
          </section>
        </Match>
        <Match when={screen().name === 'sign-in'}>
          <section class="app__card" aria-labelledby="sign-in-heading">
            <h1 class="app__title" id="sign-in-heading">
              Sign in
            </h1>
            <Show when={landing}>
              <p class="app__body">Sign in to pair your TV or other device. You'll type its code next.</p>
            </Show>
            <form class="app__form" onSubmit={onSignIn}>
              <label class="app__field">
                <span>Username</span>
                <input name="username" autocomplete="username" required />
              </label>
              <label class="app__field">
                <span>Password</span>
                <input name="password" type="password" autocomplete="current-password" required />
              </label>
              <label class="app__check">
                <input name="shared" type="checkbox" />
                <span>This is a shared computer</span>
              </label>
              <p class="app__body">On a shared computer, you're signed out when the browser closes.</p>
              <button class="app__button" type="submit" disabled={!!busy()}>
                Sign in
              </button>
            </form>
          </section>
        </Match>
        <Match when={screen().name === 'profiles' && (screen() as Extract<Screen, { name: 'profiles' }>)}>
          {(s) => (
            <ProfilePicker
              profiles={s().profiles}
              focusId={s().focusId}
              lastId={s().lastId}
              needsPin={(p) => pinNeeded(s().profiles.find((c) => c.id === s().currentId), p) !== 'none'}
              disabled={!!busy() || !!pinAsk()}
              onPick={(chosenProfile) => pick(chosenProfile, s())}
              {...(s().mode === 'switch' ? { onCancel: backToProfile } : {})}
            />
          )}
        </Match>
        <Match when={screen().name === 'switching'}>
          <section class="app__card" aria-labelledby="switching-heading">
            <h1 class="app__title" id="switching-heading">
              Switching profile
            </h1>
          </section>
        </Match>
        <Match when={screen().name === 'outside' && profile()}>
          {(p) => (
            <Suspense fallback={<p class="app__status">Loading…</p>}>
              <OutsideHours name={p().name} windows={p().time_windows} busy={!!busy()} onSwitch={onSwitch} onCheck={checkHours} />
            </Suspense>
          )}
        </Match>
        <Match when={screen().name === 'leave-blocked' && profile()}>
          {(p) => (
            <section class="app__card" aria-labelledby="leave-blocked-heading">
              <h1 class="app__title" id="leave-blocked-heading">
                This profile has no PIN
              </h1>
              <p class="app__body">
                {p().name}'s profile has no PIN, so it can't be left with one. A grown-up can sign in again with the account password, or give
                it a PIN in Profiles and PINs.
              </p>
              <button class="app__button" type="button" onClick={usePassword}>
                Use the account password
              </button>
              <button class="app__back" type="button" onClick={backToProfile}>
                Cancel
              </button>
            </section>
          )}
        </Match>
        <Match when={screen().name === 'profile-admin' && server.scope}>
          {(scope) => (
            <Show when={mayManageProfiles()} fallback={<NotAllowed onBack={backHome} who="Only a grown-up who manages this account's profiles can open this." />}>
              <Suspense fallback={<p class="app__status">Loading the profiles…</p>}>
                <ProfilesAdmin client={server.client} userId={scope().userId} permissions={permissions()} onBack={backHome} />
              </Suspense>
            </Show>
          )}
        </Match>
        <Match when={screen().name === 'confirm' && (screen() as Extract<Screen, { name: 'confirm' }>)}>
          {(s) => (
            <section class="app__card" aria-labelledby="confirm-heading">
              <h1 class="app__title" id="confirm-heading">
                Switch profile
              </h1>
              <p class="app__body">
                {s().child
                  ? 'Leaving a kids profile without its PIN needs the account password. Ask a grown-up.'
                  : 'Enter the account password to switch profiles.'}
              </p>
              <form class="app__form" onSubmit={onConfirm}>
                <label class="app__field">
                  <span>Username</span>
                  <input name="username" autocomplete="username" value={s().username} required />
                </label>
                <label class="app__field">
                  <span>Password</span>
                  <input name="password" type="password" autocomplete="current-password" required />
                </label>
                <button class="app__button" type="submit" disabled={!!busy()}>
                  Continue
                </button>
              </form>
              <button class="app__back" type="button" onClick={backToProfile}>
                Cancel
              </button>
            </section>
          )}
        </Match>
        <Match when={screen().name === 'home' && (screen() as Extract<Screen, { name: 'home' }>)}>
          {(s) => (
            <HomeScreen
              libraries={s().libraries}
              rails={rails()}
              onLibrary={openLibrary}
              onItem={onItem}
            />
          )}
        </Match>
        <Match when={screen().name === 'library' && (screen() as Extract<Screen, { name: 'library' }>)}>
          {(s) => <LibraryScreen library={s().library} items={s().items} loading={s().loading} onBack={backHome} onItem={onItem} />}
        </Match>
        <Match when={screen().name === 'item' && (screen() as Extract<Screen, { name: 'item' }>)}>
          {(s) => (
            <DetailsScreen
              detail={s().detail}
              childItems={s().childItems}
              backLabel={s().back.label}
              onBack={() => s().back.go()}
              onItem={onItem}
              onPlay={(file) => go({ name: 'player', detail: s().detail, childItems: s().childItems, back: s().back, file })}
              fixMatch={mayManageLibraries() ? { client: server.client, onApplied: (result, said) => onFixed(s(), result, said) } : undefined}
            />
          )}
        </Match>
        <Match when={screen().name === 'overview'}>
          <Show when={mayOverview()} fallback={<NotAllowed onBack={backHome} />}>
            <Suspense fallback={<p class="app__status">Loading the overview…</p>}>
              <Overview
                client={server.client}
                setTimer={timer}
                now={deps.now ?? Date.now}
                resync={resyncs}
                live={liveOpen}
                onSessionEvent={onSessionEvent}
                health={mayServer()}
                onHealthEvent={onHealthEvent}
                onBack={backHome}
              />
            </Suspense>
          </Show>
        </Match>
        <Match when={screen().name === 'add-library'}>
          <Show when={mayManageLibraries()} fallback={<NotAllowed onBack={backHome} />}>
            <Suspense fallback={<p class="app__status">Loading the form…</p>}>
              <AddLibrary client={server.client} onAdded={onLibraryAdded} onBack={openLibraries} backLabel="Back to Manage libraries" />
            </Suspense>
          </Show>
        </Match>
        <Match when={screen().name === 'libraries'}>
          <Show when={mayManageLibraries()} fallback={<NotAllowed onBack={backHome} />}>
            <Suspense fallback={<p class="app__status">Loading the libraries…</p>}>
              <ManageLibraries
                client={server.client}
                scanLine={scanLineFor}
                onLibraryEvent={onLibraryEvent}
                resync={resyncs}
                onListed={(libraries) => {
                  for (const l of libraries) nameLibrary(l.id, l.name);
                }}
                onAdd={openAddLibrary}
                now={deps.now ?? Date.now}
                onBack={backHome}
              />
            </Suspense>
          </Show>
        </Match>
        <Match when={screen().name === 'pairing'}>
          <Show when={mayPairing()} fallback={<NotAllowed onBack={backHome} />}>
            <Suspense fallback={<p class="app__status">Loading the list…</p>}>
              <Pairing
                client={server.client}
                setTimer={timer}
                now={deps.now ?? Date.now}
                resync={resyncs}
                changes={pairingChanges}
                onBack={backHome}
              />
            </Suspense>
          </Show>
        </Match>
        <Match when={screen().name === 'settings' && profile()?.id}>
          {/* Keyed by profile: after a switch, the screen starts again from the new profile's settings. */}
          <Show when={profile()?.id} keyed>
            {(id) => (
              <Show when={id ? server.scope : undefined}>
                {(scope) => (
                  <Suspense fallback={<p class="app__status">Loading your settings…</p>}>
                    <Settings
                      owner={scope()}
                      client={server.client}
                      // Settings an older version kept on this browser move to the server once. Only a sign-in
                      // the server says isn't on a shared computer reads the browser's storage for them.
                      legacy={server.sharedComputer === false ? deps.memory : undefined}
                      shared={server.sharedComputer !== false}
                      child={profile()?.is_child ?? false}
                      profileName={profile()?.name ?? ''}
                      maxKbps={profile()?.max_bitrate_kbps}
                      changes={settingsChanges}
                      // The server tells this device's other tabs nothing of a save from here, so this tab does.
                      onSaved={(saved) => {
                        theme?.choose(saved.appearance);
                        live?.tell({ type: 'profile.settings_changed', profileId: scope().profileId, byDeviceId: server.deviceId ?? '' });
                      }}
                      onBack={backToProfile}
                    />
                  </Suspense>
                )}
              </Show>
            )}
          </Show>
        </Match>
        <Match when={screen().name === 'link' && (screen() as Extract<Screen, { name: 'link' }>)}>
          {(s) => (
            <Show when={mayApprove()} fallback={<NotAllowed onBack={leaveLink} who="This account can't pair devices. Ask the person who runs this server to approve it for you." />}>
              <Suspense fallback={<p class="app__status">Loading the page…</p>}>
                <DeviceCode client={server.client} setTimer={timer} now={deps.now ?? Date.now} initialCode={s().code} onBack={leaveLink} />
              </Suspense>
            </Show>
          )}
        </Match>
        <Match when={screen().name === 'player' && (screen() as Extract<Screen, { name: 'player' }>)}>
          {(s) => (
            <Player
              file={s().file}
              title={itemName(s().detail)}
              deps={props.deps}
              server={server}
              onBack={() => go({ name: 'item', detail: s().detail, childItems: s().childItems, back: s().back })}
              onOutside={() => {
                setOutsideNow(true);
                go({ name: 'outside' });
              }}
              settingsChanges={settingsChanges}
            />
          )}
        </Match>
      </Switch>
      {/* A PIN asked for (WEB-036): over the screen it was asked from, which stays as it was if it's cancelled. */}
      <Show when={pinAsk()} keyed>
        {(ask) => (
          <Suspense>
            <PinEntry
              purpose={ask.purpose}
              name={ask.owner.name}
              submit={(pin) => submitPin(ask, pin)}
              lockedUntil={pinLocks.get(ask.owner.id)}
              onLocked={(until) => pinLocks.set(ask.owner.id, until)}
              other={ask.purpose === 'leave' ? { label: 'Use the account password instead', go: usePassword } : undefined}
              now={deps.now ?? Date.now}
              setTimer={timer}
              onClose={() => setPinAsk(undefined)}
            />
          </Suspense>
        )}
      </Show>
    </main>
  );
}

function Player(props: {
  file: MediaFile;
  /** The item's name, for the heading and the video's label. */
  title: string;
  deps: AppDeps;
  server: SessionKeeper;
  onBack: () => void;
  /** The server refused the start because the profile is outside its viewing hours (SRV-037). */
  onOutside: () => void;
  /** Goes up when the profile's settings change elsewhere, so the subtitles take the new style. */
  settingsChanges?: Accessor<number> | undefined;
}): JSX.Element {
  const [result, setResult] = createSignal<StartPlaybackResult>();
  const [status, setStatus] = createSignal('Asking the server how to play this…');
  const [error, setError] = createSignal<string>();
  let player: PlayerAdapter | undefined;
  let stopped = false;
  let video: HTMLVideoElement | undefined;
  // Where the player is, for the admins' live list (SRV-292). Only once the server has named the session.
  let reporter: ProgressReporter | undefined;
  let unwatch: (() => void) | undefined;

  const begin = async (video: HTMLVideoElement) => {
    try {
      player = props.deps.createPlayer(video);
      player.subscribe((event) => {
        if (event.type === 'error' && event.error.fatal) setError(`The player stopped: ${event.error.code}.`);
      });
      const caps = await props.deps.probe();
      const started = await start(props.server.client, props.file.id, caps, {
        ...(props.deps.sleep ? { sleep: props.deps.sleep } : {}),
        onWaiting: () => setStatus('The server is still getting ready. Trying again…'),
      });
      if (stopped) {
        if (started.started) void stopSession(props.server.client, started.answer);
        return;
      }
      setResult(started);
      if (!started.started) {
        setStatus('');
        return;
      }
      setStatus('Loading…');
      const sessionId = started.answer.session_id;
      if (sessionId) {
        const keeper = props.server;
        reporter = new ProgressReporter({
          sessionId,
          origin: keeper.origin,
          fetch: (input, init) => keeper.authorizedFetch(input, init),
          now: props.deps.now ?? Date.now,
          setTimer:
            props.deps.setTimer ??
            ((fn, ms) => {
              const id = setTimeout(fn, ms);
              return () => clearTimeout(id);
            }),
          online: () => globalThis.navigator?.onLine ?? true,
        });
        unwatch = watchPlayback(video, reporter, typeof window === 'undefined' ? undefined : window);
      }
      // The keeper, not its current token: the header follows each refresh during the film.
      const keeper = props.server;
      await player.load(mediaRefFor(started.answer, keeper.origin, player.id, keeper.token.bind(keeper)), 0);
      await player.play();
      setStatus('');
    } catch (e) {
      setStatus('');
      if (isOutsideHours(e)) props.onOutside();
      else setError(sayError(e));
    }
  };

  onMount(() => {
    if (video) void begin(video);
  });
  onCleanup(() => {
    stopped = true;
    // The last position goes before the player lets go of the film, and before the session ends.
    const at = (video?.currentTime ?? 0) * 1000;
    unwatch?.();
    const last = reporter?.finish(at) ?? Promise.resolve();
    player?.stop();
    const r = result();
    if (r?.started) void last.then(() => stopSession(props.server.client, r.answer));
  });

  return (
    <section class="app__card app__player" aria-labelledby="player-heading">
      <button class="app__back" type="button" onClick={() => props.onBack()}>
        Stop and go back
      </button>
      <h1 class="app__title" id="player-heading">
        {props.title}
      </h1>
      <video class="app__video" ref={(el) => (video = el)} controls playsinline aria-label={`Playing ${props.title}`} />
      <Show when={status()}>
        <p class="app__status" role="status">
          {status()}
        </p>
      </Show>
      <Show when={error()}>
        <p class="app__error" role="alert">
          {error()}
        </p>
      </Show>
      <Show when={video && result()?.started && result()?.answer.subtitles?.length ? result()?.answer.subtitles : undefined}>
        {(tracks) => (
          <Suspense fallback={<p class="app__status">Loading the subtitles…</p>}>
            <Subtitles
              video={video!}
              tracks={tracks()}
              origin={props.server.origin}
              fetch={(input) => props.server.authorizedFetch(input)}
              client={props.server.client}
              profileId={props.server.scope?.profileId}
              changes={props.settingsChanges}
            />
          </Suspense>
        )}
      </Show>
      <Show when={result()}>{(r) => <StreamDetails answer={r().answer} />}</Show>
    </section>
  );
}
