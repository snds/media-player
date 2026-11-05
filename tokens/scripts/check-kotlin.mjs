// Compiles the generated Kotlin against real Compose classes, runs it on a JVM and compares every value
// with generated/table.json. It needs no Android SDK, so it runs where the SDK licence hasn't been accepted.
// It proves the Kotlin compiles against Compose. It doesn't prove the Gradle module builds; CI does that.
//
// Needs: a JDK 21 (DS_JAVA_HOME, else JAVA_HOME) and these jars in the Gradle cache (GRADLE_USER_HOME, else
// ~/.gradle). `gradle assembleRelease` in kotlin/ds-tokens fills it, through its fetchCheckKotlinJars task.
import { spawnSync } from 'node:child_process';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { TOKENS_ROOT, modeKey, constant } from '../lib/table.mjs';
import { dimensionToPoints, roundFloat } from '../lib/units.mjs';
import { OUTPUTS } from '../lib/drift.mjs';

const KOTLIN = '2.4.21';
const COMPOSE = '1.12.1';
const javaHome = process.env.DS_JAVA_HOME || process.env.JAVA_HOME;
if (!javaHome) fail('Set DS_JAVA_HOME or JAVA_HOME to a JDK 21.');
const java = path.join(javaHome, 'bin', 'java');
const cache = path.join(process.env.GRADLE_USER_HOME || path.join(os.homedir(), '.gradle'), 'caches/modules-2/files-2.1');
const work = path.join(process.env.DS_TOOL_BUILD || path.join(TOKENS_ROOT, '.tool-build'), 'kotlin');
fs.rmSync(work, { recursive: true, force: true });
fs.mkdirSync(work, { recursive: true });

function fail(msg) {
  console.error(`Kotlin check could not run: ${msg}`);
  process.exit(2);
}

const FILL_CACHE = 'Run `gradle assembleRelease` in tokens/kotlin/ds-tokens first, with the same GRADLE_USER_HOME.';

function findArtifact(group, name, version, exts = ['jar', 'aar']) {
  const dir = path.join(cache, group, name);
  if (!fs.existsSync(dir)) fail(`${group}:${name} is not in the Gradle cache at ${cache}. ${FILL_CACHE}`);
  const versions = version ? [version] : fs.readdirSync(dir).sort();
  for (const v of versions.reverse()) {
    const vDir = path.join(dir, v);
    if (!fs.existsSync(vDir)) continue;
    for (const hash of fs.readdirSync(vDir)) {
      for (const f of fs.readdirSync(path.join(vDir, hash))) {
        if (exts.some((e) => f.endsWith(`.${e}`)) && !f.includes('-sources')) return path.join(vDir, hash, f);
      }
    }
  }
  fail(`${group}:${name}:${version ?? 'any'} has no jar or aar in the Gradle cache at ${cache}. ${FILL_CACHE}`);
}

function classesOf(file, name) {
  if (file.endsWith('.jar')) return file;
  const dir = path.join(work, 'libs', name);
  fs.mkdirSync(dir, { recursive: true });
  const r = spawnSync('unzip', ['-qo', file, 'classes.jar', '-d', dir]);
  if (r.status !== 0) fail(`can't unpack ${file}`);
  return path.join(dir, 'classes.jar');
}

const compilerCp = [
  ['org.jetbrains.kotlin', 'kotlin-compiler-embeddable', KOTLIN],
  ['org.jetbrains.kotlin', 'kotlin-stdlib', KOTLIN],
  ['org.jetbrains.kotlin', 'kotlin-script-runtime', KOTLIN],
  ['org.jetbrains.kotlin', 'kotlin-reflect'],
  ['org.jetbrains.kotlin', 'kotlin-daemon-embeddable', KOTLIN],
  ['org.jetbrains.kotlinx', 'kotlinx-coroutines-core-jvm'],
  ['org.jetbrains', 'annotations'],
].map(([g, n, v]) => findArtifact(g, n, v));

const composeCp = [
  ['androidx.compose.ui', 'ui-graphics-android', COMPOSE],
  ['androidx.compose.ui', 'ui-unit-android', COMPOSE],
  ['androidx.compose.ui', 'ui-text-android', COMPOSE],
  ['androidx.compose.ui', 'ui-geometry-android', COMPOSE],
  ['androidx.compose.ui', 'ui-util-android', COMPOSE],
  ['androidx.compose.animation', 'animation-core-android', COMPOSE],
  ['androidx.compose.runtime', 'runtime-android'],
  ['androidx.annotation', 'annotation-jvm'],
  ['androidx.collection', 'collection-jvm'],
  ['org.jetbrains.kotlinx', 'kotlinx-coroutines-core-jvm'],
  ['org.jetbrains.kotlin', 'kotlin-stdlib', KOTLIN],
].map(([g, n, v]) => classesOf(findArtifact(g, n, v), n));

const table = JSON.parse(fs.readFileSync(path.join(TOKENS_ROOT, OUTPUTS.table), 'utf8'));
const pasc = (s) => s[0].toUpperCase() + s.slice(1);

// The harness prints one line per token per mode.
const printers = {
  color: (n) => `"%08x".format(d.${n}.toArgb())`,
  dimension: (n) => `d.${n}.value`,
  duration: (n) => `d.${n}`,
  number: (n) => `d.${n}`,
  cubicBezier: (n) => `d.${n}.transform(0.5f)`,
  transition: (n) => `"\${d.${n}.durationMillis}/\${d.${n}.delayMillis}"`,
  typography: (n) => `"\${d.${n}.fontSize.value}/\${d.${n}.lineHeight.value}/\${d.${n}.fontWeight?.weight}/\${d.${n}.letterSpacing.value}"`,
};
const harness = `import ds.tokens.*
import androidx.compose.ui.graphics.toArgb
fun main() {
${table.modes
  .map((m) => {
    const args = table.axes.map((a) => `DS${pasc(a)}.${constant(m[a])}`).join(', ');
    const lines = table.tokens.map((t) => `    println("${modeKey(table.axes, m)} ${t.name} \${${printers[t.type](t.name)}}")`);
    return `  run {\n    val d = dsTokens(${args})\n${lines.join('\n')}\n  }`;
  })
  .join('\n')}
  val a = dsTokens(DSForm.TV, DSTheme.LIGHT)
  val b = dsTokens(DSForm.TV, DSTheme.DARK)
  println("tvlight fallback \${a == b}")
}
`;
const harnessFile = path.join(work, 'Main.kt');
fs.writeFileSync(harnessFile, harness);

const out = path.join(work, 'out');
console.log(`Compiling with Kotlin ${KOTLIN} against Compose ${COMPOSE} classes...`);
const c = spawnSync(
  java,
  [
    '-cp', compilerCp.join(path.delimiter),
    'org.jetbrains.kotlin.cli.jvm.K2JVMCompiler',
    '-no-stdlib', '-no-reflect', '-jvm-target', '17', '-Werror',
    '-classpath', composeCp.join(path.delimiter),
    '-d', out,
    path.join(TOKENS_ROOT, OUTPUTS.kotlin),
    harnessFile,
  ],
  { encoding: 'utf8', env: { ...process.env, JAVA_TOOL_OPTIONS: '' } },
);
if (c.status !== 0) {
  console.error(c.stdout, c.stderr);
  console.error('FAIL: the generated Kotlin does not compile.');
  process.exit(1);
}
console.log('Compile: OK');

const r = spawnSync(java, ['-cp', [out, ...composeCp].join(path.delimiter), 'MainKt'], {
  encoding: 'utf8',
  env: { ...process.env, JAVA_TOOL_OPTIONS: '' },
  maxBuffer: 64 * 1024 * 1024,
});
if (r.status !== 0) {
  console.error(r.stderr.split('\n').slice(0, 12).join('\n'));
  console.error('FAIL: the harness crashed on the JVM.');
  process.exit(1);
}

const actual = new Map(
  r.stdout.trim().split('\n').map((l) => {
    const [k, n, ...rest] = l.split(' ');
    return [`${k} ${n}`, rest.join(' ')];
  }),
);
const kotlinFloat = (n) => String(Number.isInteger(n) ? `${n}.0` : n);
const easeMid = ([x1, y1, x2, y2]) => {
  // Solves a CSS-style bezier at x = 0.5, to compare with Compose's own result.
  let lo = 0, hi = 1, t = 0.5;
  const bez = (a, b, s) => 3 * a * (1 - s) ** 2 * s + 3 * b * (1 - s) * s ** 2 + s ** 3;
  for (let i = 0; i < 60; i++) {
    t = (lo + hi) / 2;
    if (bez(x1, x2, t) < 0.5) lo = t; else hi = t;
  }
  return bez(y1, y2, t);
};
const expectedOf = (t, v) => {
  switch (t.type) {
    case 'color':
      return Math.round(v.a * 255).toString(16).padStart(2, '0') + v.hex.slice(1);
    case 'dimension':
      return kotlinFloat(dimensionToPoints(v));
    case 'duration':
      return String(v);
    case 'number':
      return kotlinFloat(v);
    case 'transition':
      return `${v.durationMs}/${v.delayMs}`;
    case 'typography': {
      const size = dimensionToPoints(v.fontSize);
      return `${kotlinFloat(size)}/${kotlinFloat(roundFloat(size * v.lineHeight))}/${v.fontWeight}/${kotlinFloat(dimensionToPoints(v.letterSpacing))}`;
    }
    default:
      return null;
  }
};
let checks = 0;
const wrong = [];
for (const m of table.modes) {
  const key = modeKey(table.axes, m);
  for (const t of table.tokens) {
    const got = actual.get(`${key} ${t.name}`);
    const v = t.values[key];
    checks++;
    if (t.type === 'cubicBezier') {
      if (Math.abs(Number(got) - easeMid(v)) > 0.005) wrong.push(`${key} ${t.name}: got ${got}, want about ${easeMid(v)}`);
    } else if (got !== expectedOf(t, v)) {
      wrong.push(`${key} ${t.name}: got ${got}, want ${expectedOf(t, v)}`);
    }
  }
}
if (actual.get('tvlight fallback') !== 'true') wrong.push('Light on TV did not fall back to dark.');
if (wrong.length) {
  console.error(wrong.slice(0, 20).join('\n'));
  console.error(`FAIL: ${wrong.length} of ${checks} values wrong.`);
  process.exit(1);
}
console.log(`Run on JVM: ${checks} token values match generated/table.json; light on TV falls back to dark.`);
