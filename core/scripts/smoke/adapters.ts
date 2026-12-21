// CORE-127: the generated adapter interfaces type-check strictly, implemented the way an app
// would, for a device that has nothing ("not supported here" is a valid adapter, core/05
// section 1). Prints nothing, so the smoke lines stay the same in every language.
import {
  A11yBridge, AdapterEvents, AdapterFailure, AudioOutputCaps, BackgroundWork, CastHandoff, DisplayCaps,
  Entitlements, FactFlag, FileStore, InputModel, LauncherIntegration, Lifecycle, MediaSession,
  NetworkAccess, Notifications, PlayerEngine, TelemetrySink,
} from "../../generated/ts/index";

const unknown: FactFlag = { state: "unknown", source: "default" };
const no = (): never => {
  throw new AdapterFailure({ type: "notSupported" });
};
const listen = (_events: AdapterEvents): void => {};

export const playerEngine: PlayerEngine = {
  capabilities: () => ({
    engineId: "none", containers: [], video: [], audio: [], subtitles: [], selectTracks: false, setRate: false,
  }),
  listen,
  load: () => {
    throw new AdapterFailure({ type: "failed", reason: "nothing to play with" });
  },
  play: () => {}, pause: () => {}, seek: (_positionMs: number) => {},
  selectAudio: no, selectSubtitle: no, setRate: no, stop: () => {},
};

export const displayCaps: DisplayCaps = {
  capabilities: () => ({ control: "noControl", hdrAccepted: [], matchFrameRate: unknown, peakNits: null }),
  listen, request: no, restore: () => {},
};

export const audioOutputCaps: AudioOutputCaps = {
  capabilities: () => ({
    control: "noControl", route: "speaker", passthrough: [],
    pcmMaxChannels: { value: 2, state: "unknown", source: "default" }, spatial: unknown, matAvailable: unknown,
  }),
  listen, prepare: no,
};

export const mediaSession: MediaSession = {
  capabilities: () => ({ nowPlaying: false, commands: [] }), listen, publish: no, clear: () => {},
};

export const fileStore: FileStore = {
  capabilities: () => ({
    database: { path: null, durability: "purgeable" }, cache: { path: null, durability: "temporary" },
    downloads: null, guaranteedKib: null,
  }),
  listen, freeMib: () => 0,
};

export const networkAccess: NetworkAccess = {
  capabilities: () => ({
    localNetworkPrompt: false, mdns: false, ssdp: false, cleartextLan: false, selfSignedPinning: false,
    allowedDomains: [],
  }),
  listen,
  localNetworkStatus: () => "notNeeded",
  requestLocalNetwork: no,
  reachability: () => ({ kind: "other", metered: false, constrained: false }),
};

export const backgroundWork: BackgroundWork = {
  capabilities: () => ({ kinds: [], survivesRelaunch: false }), listen, schedule: no, cancel: () => {},
};

export const launcherIntegration: LauncherIntegration = {
  capabilities: () => ({ hooks: [], deepLinks: false }), listen, publish: no,
};

export const inputModel: InputModel = {
  capabilities: () => ({
    dpad: unknown, pointer: unknown, touch: unknown, keyboard: unknown, gamepad: unknown, voiceSearch: unknown,
    numberKeys: unknown, colorKeys: unknown, mediaKeys: unknown, backKey: unknown, menuKey: unknown,
  }),
  keyMap: () => [],
  textEntryRoutes: () => ["onScreenKeyboard"],
};

export const a11yBridge: A11yBridge = {
  capabilities: () => ({ announce: false, settings: false }), listen, settings: no, announce: no,
};

export const notifications: Notifications = {
  capabilities: () => ({ local: false, push: "noPush" }), notify: no, cancel: no,
};

export const castHandoff: CastHandoff = {
  capabilities: () => ({ sender: false, receiver: false, targetKinds: [] }), listen, targets: no, send: no,
};

export const entitlements: Entitlements = {
  capabilities: () => ({ store: false }), current: () => ({ type: "free" }),
};

export const telemetrySink: TelemetrySink = {
  capabilities: () => ({ destination: "localRing" }), emit: (_eventJson: string) => {},
};

export const lifecycle: Lifecycle = {
  capabilities: () => ({ suspendDeadline: false, memoryWarnings: false, osUser: false }),
  // `Started` comes after `listen` returns, never from inside it.
  listen: (events) => {
    queueMicrotask(() => events.onEvent({ type: "lifecycle", event: { type: "started", cold: true, launchUri: null } }));
  },
};
