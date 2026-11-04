// GENERATED FILE. Do not edit by hand.
// Source: tokens/src. Rebuild with: pnpm --dir tokens run build
// PLACEHOLDER VALUES. Neutral stand-ins until DS-003 to DS-006 settle the visual direction.

export type DSForm = "handheld" | "desktop" | "tv";
export type DSTheme = "dark" | "light" | "high-contrast";
export type DSMotion = "full" | "reduced";

export interface DSMode {
  form: DSForm;
  theme: DSTheme;
  motion: DSMotion;
}

export const defaultMode: DSMode = { form: "handheld", theme: "dark", motion: "full" };

export const modeValues = { form: ["handheld", "desktop", "tv"], theme: ["dark", "light", "high-contrast"], motion: ["full", "reduced"] } as const;

export type DSCurve = readonly [number, number, number, number];
export interface DSTransition { readonly durationMs: number; readonly delayMs: number; readonly easing: DSCurve }
export interface DSTypography { readonly fontFamily: readonly string[]; readonly fontSizePx: number; readonly fontWeight: number; readonly lineHeight: number; readonly letterSpacingPx: number }

/** Colours are CSS strings, dimensions are px, durations are ms. */
export interface DSTokens {
  readonly colorAccent: string;
  readonly colorBorderSubtle: string;
  readonly colorDynamicAccent: string;
  readonly colorDynamicOnAccent: string;
  readonly colorDynamicScrim: string;
  readonly colorFocusRing: string;
  readonly colorScrim: string;
  readonly colorSurfaceBase: string;
  readonly colorSurfaceOverlay: string;
  readonly colorSurfaceRaised: string;
  readonly colorTextOnAccent: string;
  readonly colorTextPrimary: string;
  readonly colorTextSecondary: string;
  readonly focusRingWidth: number;
  readonly focusRingWidthHighContrast: number;
  readonly focusScale: number;
  readonly motionDurationBase: number;
  readonly motionDurationFast: number;
  readonly motionDurationScene: number;
  readonly motionDurationSlow: number;
  readonly motionEasingEmphasised: DSCurve;
  readonly motionEasingEnter: DSCurve;
  readonly motionEasingExit: DSCurve;
  readonly motionEasingStandard: DSCurve;
  readonly motionFocusEnter: DSTransition;
  readonly motionHeroCrossfade: DSTransition;
  readonly motionRailDistance: number;
  readonly motionSheetEnter: DSTransition;
  readonly posterCardFocusScale: number;
  readonly posterCardGap: number;
  readonly posterCardRadius: number;
  readonly scrubberTrackHeight: number;
  readonly sizeHitMin: number;
  readonly sizeRadiusLg: number;
  readonly sizeRadiusMd: number;
  readonly sizeRadiusSm: number;
  readonly sizeSafeAreaBlock: number;
  readonly sizeSafeAreaInline: number;
  readonly sizeSpaceLg: number;
  readonly sizeSpaceMd: number;
  readonly sizeSpaceSm: number;
  readonly sizeSpaceXl: number;
  readonly sizeSpaceXs: number;
  readonly sizeTypeBody: number;
  readonly sizeTypeCaption: number;
  readonly sizeTypeDisplay: number;
  readonly sizeTypeHeadline: number;
  readonly sizeTypeLabel: number;
  readonly sizeTypeTimecode: number;
  readonly sizeTypeTitle: number;
  readonly typeBody: DSTypography;
  readonly typeCaption: DSTypography;
  readonly typeDisplay: DSTypography;
  readonly typeHeadline: DSTypography;
  readonly typeLabel: DSTypography;
  readonly typeTimecode: DSTypography;
  readonly typeTitle: DSTypography;
}

/** Applies the shared rule: TV is dark only, so light on TV falls back to dark. */
export function normaliseMode(mode: Partial<DSMode> = {}): DSMode {
  const m: DSMode = { ...defaultMode, ...mode };
  return m.form === "tv" && m.theme === "light" ? { ...m, theme: "dark" } : m;
}

export function dsTokens(mode: Partial<DSMode> = {}): DSTokens {
  const { form, theme, motion } = normaliseMode(mode);
  void [form, theme, motion];
  return {
    colorAccent: ({ "dark": "#d0d0d0", "light": "#404040", "high-contrast": "#ffffff" } as const)[theme] as string,
    colorBorderSubtle: ({ "dark": "#585858", "light": "#b0b0b0", "high-contrast": "#ffffff" } as const)[theme] as string,
    colorDynamicAccent: ({ "dark": "#d0d0d0", "light": "#404040", "high-contrast": "#ffffff" } as const)[theme] as string,
    colorDynamicOnAccent: ({ "dark": "#121212", "light": "#f5f5f5", "high-contrast": "#000000" } as const)[theme] as string,
    colorDynamicScrim: "rgb(0 0 0 / 0.6)",
    colorFocusRing: ({ "dark": "#ffffff", "light": "#000000", "high-contrast": "#ffffff" } as const)[theme] as string,
    colorScrim: "rgb(0 0 0 / 0.6)",
    colorSurfaceBase: ({ "dark": "#121212", "light": "#f5f5f5", "high-contrast": "#000000" } as const)[theme] as string,
    colorSurfaceOverlay: ({ "dark": "#404040", "light": "#e8e8e8", "high-contrast": "#000000" } as const)[theme] as string,
    colorSurfaceRaised: ({ "dark": "#2a2a2a", "light": "#ffffff", "high-contrast": "#000000" } as const)[theme] as string,
    colorTextOnAccent: ({ "dark": "#121212", "light": "#f5f5f5", "high-contrast": "#000000" } as const)[theme] as string,
    colorTextPrimary: ({ "dark": "#f5f5f5", "light": "#121212", "high-contrast": "#ffffff" } as const)[theme] as string,
    colorTextSecondary: ({ "dark": "#d0d0d0", "light": "#404040", "high-contrast": "#ffffff" } as const)[theme] as string,
    focusRingWidth: ({ "handheld": { "dark": 2, "light": 2, "high-contrast": 4 }, "desktop": { "dark": 2, "light": 2, "high-contrast": 4 }, "tv": { "dark": 6, "light": 6, "high-contrast": 8 } } as const)[form][theme] as number,
    focusRingWidthHighContrast: ({ "handheld": 4, "desktop": 4, "tv": 8 } as const)[form] as number,
    focusScale: ({ "handheld": 1, "desktop": 1, "tv": 1.08 } as const)[form] as number,
    motionDurationBase: ({ "full": 200, "reduced": 0 } as const)[motion] as number,
    motionDurationFast: ({ "full": 120, "reduced": 0 } as const)[motion] as number,
    motionDurationScene: ({ "full": 480, "reduced": 0 } as const)[motion] as number,
    motionDurationSlow: ({ "full": 320, "reduced": 0 } as const)[motion] as number,
    motionEasingEmphasised: [0.2, 0, 0, 1.2],
    motionEasingEnter: [0, 0, 0.2, 1],
    motionEasingExit: [0.4, 0, 1, 1],
    motionEasingStandard: [0.2, 0, 0, 1],
    motionFocusEnter: ({ "full": { durationMs: 200, delayMs: 0, easing: [0.2, 0, 0, 1.2] }, "reduced": { durationMs: 0, delayMs: 0, easing: [0.2, 0, 0, 1] } } as const)[motion] as DSTransition,
    motionHeroCrossfade: ({ "full": { durationMs: 480, delayMs: 0, easing: [0.2, 0, 0, 1] }, "reduced": { durationMs: 120, delayMs: 0, easing: [0.2, 0, 0, 1] } } as const)[motion] as DSTransition,
    motionRailDistance: ({ "handheld": { "full": 24, "reduced": 0 }, "desktop": { "full": 24, "reduced": 0 }, "tv": { "full": 64, "reduced": 0 } } as const)[form][motion] as number,
    motionSheetEnter: ({ "full": { durationMs: 320, delayMs: 0, easing: [0, 0, 0.2, 1] }, "reduced": { durationMs: 120, delayMs: 0, easing: [0.2, 0, 0, 1] } } as const)[motion] as DSTransition,
    posterCardFocusScale: ({ "handheld": 1, "desktop": 1, "tv": 1.08 } as const)[form] as number,
    posterCardGap: ({ "handheld": 8, "desktop": 8, "tv": 16 } as const)[form] as number,
    posterCardRadius: 8,
    scrubberTrackHeight: 4,
    sizeHitMin: ({ "handheld": 48, "desktop": 24, "tv": 64 } as const)[form] as number,
    sizeRadiusLg: 16,
    sizeRadiusMd: 8,
    sizeRadiusSm: 4,
    sizeSafeAreaBlock: ({ "handheld": 0, "desktop": 0, "tv": 54 } as const)[form] as number,
    sizeSafeAreaInline: ({ "handheld": 0, "desktop": 0, "tv": 96 } as const)[form] as number,
    sizeSpaceLg: ({ "handheld": 24, "desktop": 24, "tv": 40 } as const)[form] as number,
    sizeSpaceMd: ({ "handheld": 16, "desktop": 16, "tv": 24 } as const)[form] as number,
    sizeSpaceSm: ({ "handheld": 8, "desktop": 8, "tv": 16 } as const)[form] as number,
    sizeSpaceXl: ({ "handheld": 32, "desktop": 32, "tv": 64 } as const)[form] as number,
    sizeSpaceXs: ({ "handheld": 4, "desktop": 4, "tv": 8 } as const)[form] as number,
    sizeTypeBody: ({ "handheld": 16, "desktop": 14, "tv": 30 } as const)[form] as number,
    sizeTypeCaption: ({ "handheld": 12, "desktop": 12, "tv": 24 } as const)[form] as number,
    sizeTypeDisplay: ({ "handheld": 40, "desktop": 40, "tv": 72 } as const)[form] as number,
    sizeTypeHeadline: ({ "handheld": 20, "desktop": 20, "tv": 40 } as const)[form] as number,
    sizeTypeLabel: ({ "handheld": 14, "desktop": 13, "tv": 24 } as const)[form] as number,
    sizeTypeTimecode: ({ "handheld": 14, "desktop": 14, "tv": 28 } as const)[form] as number,
    sizeTypeTitle: ({ "handheld": 28, "desktop": 28, "tv": 48 } as const)[form] as number,
    typeBody: ({ "handheld": { fontFamily: ["system-ui", "sans-serif"], fontSizePx: 16, fontWeight: 400, lineHeight: 1.5, letterSpacingPx: 0 }, "desktop": { fontFamily: ["system-ui", "sans-serif"], fontSizePx: 14, fontWeight: 400, lineHeight: 1.5, letterSpacingPx: 0 }, "tv": { fontFamily: ["system-ui", "sans-serif"], fontSizePx: 30, fontWeight: 400, lineHeight: 1.5, letterSpacingPx: 0 } } as const)[form] as DSTypography,
    typeCaption: ({ "handheld": { fontFamily: ["system-ui", "sans-serif"], fontSizePx: 12, fontWeight: 400, lineHeight: 1.5, letterSpacingPx: 0 }, "desktop": { fontFamily: ["system-ui", "sans-serif"], fontSizePx: 12, fontWeight: 400, lineHeight: 1.5, letterSpacingPx: 0 }, "tv": { fontFamily: ["system-ui", "sans-serif"], fontSizePx: 24, fontWeight: 400, lineHeight: 1.5, letterSpacingPx: 0 } } as const)[form] as DSTypography,
    typeDisplay: ({ "handheld": { fontFamily: ["system-ui", "sans-serif"], fontSizePx: 40, fontWeight: 700, lineHeight: 1.2, letterSpacingPx: 0 }, "desktop": { fontFamily: ["system-ui", "sans-serif"], fontSizePx: 40, fontWeight: 700, lineHeight: 1.2, letterSpacingPx: 0 }, "tv": { fontFamily: ["system-ui", "sans-serif"], fontSizePx: 72, fontWeight: 700, lineHeight: 1.2, letterSpacingPx: 0 } } as const)[form] as DSTypography,
    typeHeadline: ({ "handheld": { fontFamily: ["system-ui", "sans-serif"], fontSizePx: 20, fontWeight: 500, lineHeight: 1.2, letterSpacingPx: 0 }, "desktop": { fontFamily: ["system-ui", "sans-serif"], fontSizePx: 20, fontWeight: 500, lineHeight: 1.2, letterSpacingPx: 0 }, "tv": { fontFamily: ["system-ui", "sans-serif"], fontSizePx: 40, fontWeight: 500, lineHeight: 1.2, letterSpacingPx: 0 } } as const)[form] as DSTypography,
    typeLabel: ({ "handheld": { fontFamily: ["system-ui", "sans-serif"], fontSizePx: 14, fontWeight: 500, lineHeight: 1.5, letterSpacingPx: 0 }, "desktop": { fontFamily: ["system-ui", "sans-serif"], fontSizePx: 13, fontWeight: 500, lineHeight: 1.5, letterSpacingPx: 0 }, "tv": { fontFamily: ["system-ui", "sans-serif"], fontSizePx: 24, fontWeight: 500, lineHeight: 1.5, letterSpacingPx: 0 } } as const)[form] as DSTypography,
    typeTimecode: ({ "handheld": { fontFamily: ["system-ui", "sans-serif"], fontSizePx: 14, fontWeight: 400, lineHeight: 1.5, letterSpacingPx: 0 }, "desktop": { fontFamily: ["system-ui", "sans-serif"], fontSizePx: 14, fontWeight: 400, lineHeight: 1.5, letterSpacingPx: 0 }, "tv": { fontFamily: ["system-ui", "sans-serif"], fontSizePx: 28, fontWeight: 400, lineHeight: 1.5, letterSpacingPx: 0 } } as const)[form] as DSTypography,
    typeTitle: ({ "handheld": { fontFamily: ["system-ui", "sans-serif"], fontSizePx: 28, fontWeight: 700, lineHeight: 1.2, letterSpacingPx: 0 }, "desktop": { fontFamily: ["system-ui", "sans-serif"], fontSizePx: 28, fontWeight: 700, lineHeight: 1.2, letterSpacingPx: 0 }, "tv": { fontFamily: ["system-ui", "sans-serif"], fontSizePx: 48, fontWeight: 700, lineHeight: 1.2, letterSpacingPx: 0 } } as const)[form] as DSTypography,
  };
}

/** Custom property name for each token, for use with style attributes and var(). */
export const cssVars = {
  colorAccent: "--color-accent",
  colorBorderSubtle: "--color-border-subtle",
  colorDynamicAccent: "--color-dynamic-accent",
  colorDynamicOnAccent: "--color-dynamic-on-accent",
  colorDynamicScrim: "--color-dynamic-scrim",
  colorFocusRing: "--color-focus-ring",
  colorScrim: "--color-scrim",
  colorSurfaceBase: "--color-surface-base",
  colorSurfaceOverlay: "--color-surface-overlay",
  colorSurfaceRaised: "--color-surface-raised",
  colorTextOnAccent: "--color-text-on-accent",
  colorTextPrimary: "--color-text-primary",
  colorTextSecondary: "--color-text-secondary",
  focusRingWidth: "--focus-ring-width",
  focusRingWidthHighContrast: "--focus-ring-width-high-contrast",
  focusScale: "--focus-scale",
  motionDurationBase: "--motion-duration-base",
  motionDurationFast: "--motion-duration-fast",
  motionDurationScene: "--motion-duration-scene",
  motionDurationSlow: "--motion-duration-slow",
  motionEasingEmphasised: "--motion-easing-emphasised",
  motionEasingEnter: "--motion-easing-enter",
  motionEasingExit: "--motion-easing-exit",
  motionEasingStandard: "--motion-easing-standard",
  motionFocusEnter: "--motion-focus-enter",
  motionHeroCrossfade: "--motion-hero-crossfade",
  motionRailDistance: "--motion-rail-distance",
  motionSheetEnter: "--motion-sheet-enter",
  posterCardFocusScale: "--poster-card-focus-scale",
  posterCardGap: "--poster-card-gap",
  posterCardRadius: "--poster-card-radius",
  scrubberTrackHeight: "--scrubber-track-height",
  sizeHitMin: "--size-hit-min",
  sizeRadiusLg: "--size-radius-lg",
  sizeRadiusMd: "--size-radius-md",
  sizeRadiusSm: "--size-radius-sm",
  sizeSafeAreaBlock: "--size-safe-area-block",
  sizeSafeAreaInline: "--size-safe-area-inline",
  sizeSpaceLg: "--size-space-lg",
  sizeSpaceMd: "--size-space-md",
  sizeSpaceSm: "--size-space-sm",
  sizeSpaceXl: "--size-space-xl",
  sizeSpaceXs: "--size-space-xs",
  sizeTypeBody: "--size-type-body",
  sizeTypeCaption: "--size-type-caption",
  sizeTypeDisplay: "--size-type-display",
  sizeTypeHeadline: "--size-type-headline",
  sizeTypeLabel: "--size-type-label",
  sizeTypeTimecode: "--size-type-timecode",
  sizeTypeTitle: "--size-type-title",
  typeBody: "--type-body",
  typeCaption: "--type-caption",
  typeDisplay: "--type-display",
  typeHeadline: "--type-headline",
  typeLabel: "--type-label",
  typeTimecode: "--type-timecode",
  typeTitle: "--type-title",
} as const;
