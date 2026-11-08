// The wire form of `core_capabilities::DeviceCaps` (core/crates/capabilities/src/lib.rs), as serde writes it.
// It's typed here by hand, because the server's document leaves `capabilities` free-form.
// caps.test.ts reads the Rust source and fails when an enum or a field here no longer matches it.

/** `CAPS_SCHEMA_VERSION` in the Rust crate. */
export const CAPS_SCHEMA_VERSION = 3;

export const TRI = ['Yes', 'No', 'Unknown'] as const;
export type Tri = (typeof TRI)[number];

export const PROVENANCE = ['Default', 'Probe', 'ModelTable', 'UserOverride'] as const;
export type Provenance = (typeof PROVENANCE)[number];

export const CONTAINER = ['Matroska', 'WebM', 'Mp4', 'MpegTs', 'FragmentedMp4Hls', 'Other'] as const;
export type Container = (typeof CONTAINER)[number];

export const VIDEO_CODEC = ['H264', 'Hevc', 'Av1', 'Vp9', 'Vp8', 'Mpeg2', 'Mpeg4', 'Vc1', 'Other'] as const;
export type VideoCodec = (typeof VIDEO_CODEC)[number];

export const AUDIO_CODEC = [
  'Aac', 'Ac3', 'Eac3', 'TrueHd', 'Dts', 'DtsHdHra', 'DtsHdMa', 'Flac', 'Opus', 'Vorbis', 'Mp3', 'Pcm', 'Alac', 'Other',
] as const;
export type AudioCodec = (typeof AUDIO_CODEC)[number];

export const SUB_FORMAT = [
  'Srt', 'WebVtt', 'Ass', 'MovText', 'Ttml', 'Cea608', 'Pgs', 'VobSub', 'Dvb', 'Other',
] as const;
export type SubFormat = (typeof SUB_FORMAT)[number];

export const DEVICE_CLASS = ['App', 'CastReceiver', 'AirPlayReceiver'] as const;
export type DeviceClass = (typeof DEVICE_CLASS)[number];

export const HDR_FORMAT = ['Hdr10', 'Hdr10Plus', 'Hlg', 'DolbyVision'] as const;
export type HdrFormat = (typeof HDR_FORMAT)[number];

export const DV_PROFILE_CAP = ['P5', 'P7', 'P8_1', 'P8_4', 'P10'] as const;
export type DvProfileCap = (typeof DV_PROFILE_CAP)[number];

export const TONE_MAP_SOURCE = ['Hdr10', 'Hlg', 'DvP5'] as const;
export type ToneMapSource = (typeof TONE_MAP_SOURCE)[number];

export const BITSTREAM = ['Ac3', 'Eac3', 'Eac3Joc', 'Dts', 'DtsHdMa', 'TrueHd'] as const;
export type Bitstream = (typeof BITSTREAM)[number];

export const DECODE_PATH = ['Hardware', 'Software'] as const;
export type DecodePath = (typeof DECODE_PATH)[number];

export const DYNAMIC_RANGE = ['Sdr', 'Hdr10', 'Hlg', 'DolbyVision'] as const;
export type DynamicRange = (typeof DYNAMIC_RANGE)[number];

export const SWITCH_POLICY = ['None', 'SeamlessOnly', 'Allowed', 'UserPrefOff'] as const;
export type SwitchPolicy = (typeof SWITCH_POLICY)[number];

export const DISPLAY_SOURCE = ['HdmiEdid', 'BuiltInPanel', 'OsReported', 'Unknown'] as const;
export type DisplaySource = (typeof DISPLAY_SOURCE)[number];

export const AUDIO_ROUTE = [
  'HdmiDirect', 'HdmiArc', 'HdmiEarc', 'Spdif', 'Bluetooth', 'AirPlay', 'Speaker', 'Headphones', 'CastReceiver',
] as const;
export type AudioRoute = (typeof AUDIO_ROUTE)[number];

export interface Fact<T> {
  value: T;
  state: Tri;
  source: Provenance;
}

export interface Rational {
  num: number;
  den: number;
}

export interface DeviceModel {
  make: string;
  model: string;
  os_version: string;
}

export interface VideoDecodeFact {
  codec: VideoCodec;
  max_bit_depth: number;
  max_width: number;
  max_height: number;
  max_fps: number;
  max_level: number | null;
  path: DecodePath;
  state: Tri;
  source: Provenance;
}

export interface MatroskaStreamCaps {
  reads: Fact<boolean>;
  dolby_vision: Fact<boolean>;
  truehd: Fact<boolean>;
}

export interface EngineCaps {
  engine: string;
  containers: Fact<Container>[];
  matroska_stream: MatroskaStreamCaps;
  refused_pairs: [Container, VideoCodec][];
  video: VideoDecodeFact[];
  hdr_decode: Fact<HdrFormat>[];
  dv_profiles: Fact<DvProfileCap>[];
  dv_containers: Container[];
  can_signal_dv: Fact<boolean>;
  client_tone_map: Fact<ToneMapSource>[];
  client_hlg_to_pq: Fact<boolean>;
  client_primaries_to_709: Fact<boolean>;
  audio_decode: Fact<AudioCodec>[];
  can_emit_mat: Fact<boolean>;
  subtitle_render: Fact<SubFormat>[];
  max_bitrate_kbps: Fact<number> | null;
}

export interface DisplayMode {
  width: number;
  height: number;
  refresh: Rational;
  dynamic_range: DynamicRange;
}

export interface DisplayCapsReport {
  hdr_accepted: Fact<HdrFormat>[];
  converts_hdr_for_sdr: Fact<boolean>;
  current: DisplayMode;
  modes: DisplayMode[];
  switching: SwitchPolicy;
  peak_nits: Fact<number> | null;
  source: DisplaySource;
}

export interface AudioOutputReport {
  route: AudioRoute;
  passthrough: Fact<Bitstream>[];
  pcm_max_channels: Fact<number>;
  spatial: Fact<boolean>;
  mat_available: Fact<boolean>;
  latency_ms: number | null;
}

export interface DeviceCaps {
  schema_version: number;
  surface: string;
  device_class: DeviceClass;
  model: DeviceModel;
  engines: EngineCaps[];
  display: DisplayCapsReport;
  audio_out: AudioOutputReport;
  quirks_applied: string[];
  probed_at_ms: number;
  caps_version: number;
}

export const fact = <T>(value: T, state: Tri, source: Provenance = 'Probe'): Fact<T> => ({
  value,
  state,
  source,
});

/** `Fact::not_claimed()`: nobody says this is possible, which counts as No. */
export const notClaimed = (): Fact<boolean> => fact(false, 'No', 'Default');

/** `Fact::not_checked()`: nobody has checked, so nobody can say. */
export const notChecked = (): Fact<boolean> => fact(false, 'Unknown', 'Default');
