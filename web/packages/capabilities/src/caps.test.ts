// The TypeScript copy of DeviceCaps must match the Rust crate it mirrors. This reads the Rust source and
// fails when a variant, a field or the schema version differs, so a change in core shows up here.
import { readFileSync } from 'node:fs';
import { describe, expect, it } from 'vitest';
import * as caps from './caps';
import { probeBrowser } from './probe';
import { chromiumLike } from './fake-env';

const read = (path: string) => readFileSync(new URL(`../../../../core/crates/${path}`, import.meta.url), 'utf8');
const rust = read('capabilities/src/lib.rs') + read('mediainfo/src/lib.rs');

/** Drops comments and attributes, so only names are left to match. */
const clean = (body: string) =>
  body
    .split('\n')
    .map((line) => line.replace(/\/\/.*$/, '').replace(/#\[[^\]]*\]/g, '').trim())
    .filter(Boolean)
    .join(' ');

function rustEnum(name: string): string[] {
  const match = new RegExp(`pub enum ${name} \\{([^}]*)\\}`).exec(rust);
  if (!match) throw new Error(`no enum ${name} in the Rust source`);
  return clean(match[1]!).split(',').map((v) => v.trim()).filter(Boolean);
}

function rustFields(name: string): string[] {
  const match = new RegExp(`pub struct ${name}(?:<T>)? \\{([^}]*)\\}`).exec(rust);
  if (!match) throw new Error(`no struct ${name} in the Rust source`);
  return [...clean(match[1]!).matchAll(/pub (\w+):/g)].map((m) => m[1]!);
}

describe('caps.ts matches core_capabilities', () => {
  it('has the same schema version', () => {
    expect(rust).toContain(`pub const CAPS_SCHEMA_VERSION: u32 = ${caps.CAPS_SCHEMA_VERSION};`);
  });

  it.each([
    ['Tri', caps.TRI],
    ['Provenance', caps.PROVENANCE],
    ['Container', caps.CONTAINER],
    ['VideoCodec', caps.VIDEO_CODEC],
    ['AudioCodec', caps.AUDIO_CODEC],
    ['SubFormat', caps.SUB_FORMAT],
    ['DeviceClass', caps.DEVICE_CLASS],
    ['HdrFormat', caps.HDR_FORMAT],
    ['DvProfileCap', caps.DV_PROFILE_CAP],
    ['ToneMapSource', caps.TONE_MAP_SOURCE],
    ['Bitstream', caps.BITSTREAM],
    ['DecodePath', caps.DECODE_PATH],
    ['DynamicRange', caps.DYNAMIC_RANGE],
    ['SwitchPolicy', caps.SWITCH_POLICY],
    ['DisplaySource', caps.DISPLAY_SOURCE],
    ['AudioRoute', caps.AUDIO_ROUTE],
  ])('enum %s has the same variants', (name, ours) => {
    expect([...ours]).toEqual(rustEnum(name));
  });

  it('a probe report has exactly the fields of each Rust struct', async () => {
    const report = await probeBrowser(chromiumLike());
    const engine = report.engines[0]!;
    const keys = (value: object) => Object.keys(value).sort();
    const pairs: [string, object][] = [
      ['DeviceCaps', report],
      ['DeviceModel', report.model],
      ['EngineCaps', engine],
      ['MatroskaStreamCaps', engine.matroska_stream],
      ['VideoDecodeFact', engine.video[0]!],
      ['Fact', engine.can_emit_mat],
      ['DisplayCapsReport', report.display],
      ['DisplayMode', report.display.current],
      ['Rational', report.display.current.refresh],
      ['AudioOutputReport', report.audio_out],
    ];
    for (const [name, value] of pairs) {
      expect(keys(value), name).toEqual(rustFields(name).sort());
    }
  });

  it('notices a variant added on the Rust side', () => {
    const changed = rust.replace('pub enum HdrFormat {', 'pub enum HdrFormat {\n    Hdr10Pro,');
    const match = /pub enum HdrFormat \{([^}]*)\}/.exec(changed)!;
    const variants = clean(match[1]!).split(',').map((v) => v.trim()).filter(Boolean);
    expect(variants).not.toEqual([...caps.HDR_FORMAT]);
  });
});
