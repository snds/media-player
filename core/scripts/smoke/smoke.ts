// The same script as main.swift and smoke.kt, through the generated CoreClient and the
// WebAssembly build. Prints one line per check.
import { CoreClient, CoreFailure, wasmTransport, ViewState } from "../../generated/ts/index";
// eslint-disable-next-line @typescript-eslint/no-require-imports
declare const require: (path: string) => { CoreHandle: { start(json: string): never } };
declare const process: { argv: string[] };
declare const readFile: (path: string, encoding: string) => string;
const { CoreHandle } = require(process.argv[2]);

function play(v: ViewState): string {
  if (v.type !== "playState") return "wrong screen";
  return `position=${v.positionSecs} watched=${v.watched} continueWatching=${v.inContinueWatching}`;
}

async function main() {
  const transport = wasmTransport((json) => CoreHandle.start(json));
  const core = await CoreClient.start(transport, { installId: "smoke", profileId: "p", appVersion: "0", surface: "smoke" });
  let changes = 0;
  core.subscribe((c) => (changes += c.length));
  const film = { type: "playState", item: "film" } as const;
  console.log(`abi=${await core.abiVersion()}`);
  await core.dispatch({ type: "reportProgress", item: "film", positionSecs: 3000 });
  console.log(`progress ${play(await core.snapshot(film))}`);
  await core.dispatch({ type: "reportProgress", item: "film", positionSecs: 1200 });
  console.log(`rewind ${play(await core.snapshot(film))}`);
  await core.dispatch({ type: "markUnwatched", item: "film" });
  console.log(`unwatched ${play(await core.snapshot(film))}`);
  console.log(`changes=${changes}`);
  const s = await core.snapshot({ type: "syncStatus" });
  if (s.type === "syncStatus") console.log(`queued=${s.queuedEvents} nearlyFull=${s.queueNearlyFull}`);
  const ok = await core.call({ type: "validateServerAddress", address: "media.local:8096" });
  if (ok.type === "serverAddress") console.log(`address host=${ok.host} port=${ok.port}`);
  try {
    await core.call({ type: "validateServerAddress", address: "nope" });
  } catch (e) {
    if (e instanceof CoreFailure) console.log(`error code=${e.detail.code} fix=${e.detail.fix}`);
  }
  const described = await core.call({ type: "describeError", code: "AUTH.TOKEN_REVOKED" });
  if (described.type === "errorEntry") {
    const d = described.entry;
    console.log(`catalogue id=${d.id} severity=${d.severity} fix=${d.fix} adminOnly=${d.adminOnly} fromServer=${d.fromServer}`);
  }
  const requestJson: string = (require("fs") as unknown as { readFileSync: typeof readFile }).readFileSync("scripts/smoke/plan-request.json", "utf8");
  const planned = await core.call({ type: "planPlayback", requestJson });
  if (planned.type === "playbackPlan") {
    const p = planned.plan;
    console.log(`plan status=${p.status} delivery=${p.delivery} video=${p.video} step=${p.ladderStep} first=${p.reasons[0].code} alternatives=${p.alternatives.length}`);
  }
  const read = (require("fs") as unknown as { readFileSync: typeof readFile }).readFileSync;
  const subs = await core.call({ type: "planPlayback", requestJson: read("scripts/smoke/plan-subtitle-error.json", "utf8") });
  if (subs.type === "playbackPlan" && subs.plan.subtitleError) {
    const e = subs.plan.subtitleError;
    const flagged = subs.plan.reasons.find((r) => r.code === "SUBS.NOT_SHOWN")?.subtitleError;
    console.log(`subtitle error status=${subs.plan.status} subtitles=${subs.plan.subtitles} track=${e.track} why=${e.why} steps=${e.nextSteps.length} flagged=${flagged}`);
    const step = e.nextSteps.find((s) => s.type === "turnSubtitlesOff");
    if (step?.type === "turnSubtitlesOff") {
      const before = read("scripts/smoke/plan-subtitle-error.json", "utf8").split('"choice":')[0];
      const off = await core.call({ type: "planPlayback", requestJson: `${before}"choice":${step.choiceJson}}` });
      if (off.type === "playbackPlan") {
        const p = off.plan;
        console.log(`subtitles off status=${p.status} subtitles=${p.subtitles} video=${p.video} audio=${p.audio} error=${p.subtitleError != null}`);
      }
    }
  }
  const settings = await core.call({ type: "readSubtitleSettings", settingsJson: read("scripts/smoke/subtitle-settings.json", "utf8") });
  if (settings.type === "subtitleSettings") {
    const [a, b] = settings.settings.services;
    console.log(`settings services=${settings.settings.services.length} first=${a.id} audio=${a.canSendAudio} second=${b.id} audio=${b.canSendAudio}`);
  }
  await core.dispatch({ type: "player", item: "clip", positionSecs: 0, event: "started" });
  await core.dispatch({ type: "player", item: "clip", positionSecs: 40, event: "paused" });
  await core.dispatch({ type: "player", item: "clip", positionSecs: 40, event: "stopped" });
  const clip = await core.snapshot({ type: "playState", item: "clip" });
  const logs = await core.logsJsonLines();
  const lines = logs.split("\n").filter((l) => l.length > 0);
  const playback = lines.filter((l) => l.includes('"target":"playback"')).length;
  if (clip.type === "playState") console.log(`session position=${clip.positionSecs} log lines=${lines.length} playback=${playback}`);
  await core.restoreLogs(logs);
  console.log(`restored lines=${(await core.logsJsonLines()).split("\n").filter((l) => l.length > 0).length}`);
}

main();
