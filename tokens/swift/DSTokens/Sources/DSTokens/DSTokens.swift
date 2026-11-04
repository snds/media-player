// GENERATED FILE. Do not edit by hand.
// Source: tokens/src. Rebuild with: pnpm --dir tokens run build
// PLACEHOLDER VALUES. Neutral stand-ins until DS-003 to DS-006 settle the visual direction.

import SwiftUI

public enum DSForm: String, CaseIterable, Sendable {
    case handheld
    case desktop
    case tv
}

public enum DSTheme: String, CaseIterable, Sendable {
    case dark
    case light
    case highContrast = "high-contrast"
}

public enum DSMotion: String, CaseIterable, Sendable {
    case full
    case reduced
}

public struct DSCurve: Sendable, Equatable {
    public let x1, y1, x2, y2: Double
}

public struct DSTransition: Sendable, Equatable {
    public let duration: TimeInterval
    public let delay: TimeInterval
    public let curve: DSCurve

    public var animation: Animation {
        Animation.timingCurve(curve.x1, curve.y1, curve.x2, curve.y2, duration: duration).delay(delay)
    }
}

public enum DSFontFamily: Sendable, Equatable {
    case system
    case named(String)
}

public struct DSTypography: Sendable, Equatable {
    public let family: DSFontFamily
    public let size: CGFloat
    public let weight: Int
    public let lineHeightMultiple: Double
    public let letterSpacing: CGFloat

    /// Extra space between lines, for `.lineSpacing(_:)`. SwiftUI fonts have no line height of their own.
    public var lineSpacing: CGFloat { size * (CGFloat(lineHeightMultiple) - 1) }

    public var fontWeight: Font.Weight {
        switch weight {
        case ..<150: return .ultraLight
        case ..<250: return .thin
        case ..<350: return .light
        case ..<450: return .regular
        case ..<550: return .medium
        case ..<650: return .semibold
        case ..<750: return .bold
        case ..<850: return .heavy
        default: return .black
        }
    }

    public var font: Font {
        switch family {
        case .system: return .system(size: size, weight: fontWeight)
        case .named(let name): return .custom(name, fixedSize: size).weight(fontWeight)
        }
    }
}

public struct DSTokens: Sendable {
    public let colorAccent: Color
    public let colorBorderSubtle: Color
    /// Fallback only. Filled at runtime from artwork.
    public let colorDynamicAccent: Color
    /// Fallback only. Filled at runtime from artwork.
    public let colorDynamicOnAccent: Color
    /// Fallback only. Filled at runtime from artwork.
    public let colorDynamicScrim: Color
    public let colorFocusRing: Color
    public let colorScrim: Color
    public let colorSurfaceBase: Color
    public let colorSurfaceOverlay: Color
    public let colorSurfaceRaised: Color
    public let colorTextOnAccent: Color
    public let colorTextPrimary: Color
    public let colorTextSecondary: Color
    public let focusRingWidth: CGFloat
    public let focusRingWidthHighContrast: CGFloat
    public let focusScale: Double
    public let motionDurationBase: TimeInterval
    public let motionDurationFast: TimeInterval
    public let motionDurationScene: TimeInterval
    public let motionDurationSlow: TimeInterval
    public let motionEasingEmphasised: DSCurve
    public let motionEasingEnter: DSCurve
    public let motionEasingExit: DSCurve
    public let motionEasingStandard: DSCurve
    public let motionFocusEnter: DSTransition
    public let motionHeroCrossfade: DSTransition
    public let motionRailDistance: CGFloat
    public let motionSheetEnter: DSTransition
    public let posterCardFocusScale: Double
    public let posterCardGap: CGFloat
    public let posterCardRadius: CGFloat
    public let scrubberTrackHeight: CGFloat
    public let sizeHitMin: CGFloat
    public let sizeRadiusLg: CGFloat
    public let sizeRadiusMd: CGFloat
    public let sizeRadiusSm: CGFloat
    public let sizeSafeAreaBlock: CGFloat
    public let sizeSafeAreaInline: CGFloat
    public let sizeSpaceLg: CGFloat
    public let sizeSpaceMd: CGFloat
    public let sizeSpaceSm: CGFloat
    public let sizeSpaceXl: CGFloat
    public let sizeSpaceXs: CGFloat
    public let sizeTypeBody: CGFloat
    public let sizeTypeCaption: CGFloat
    public let sizeTypeDisplay: CGFloat
    public let sizeTypeHeadline: CGFloat
    public let sizeTypeLabel: CGFloat
    public let sizeTypeTimecode: CGFloat
    public let sizeTypeTitle: CGFloat
    public let typeBody: DSTypography
    public let typeCaption: DSTypography
    public let typeDisplay: DSTypography
    public let typeHeadline: DSTypography
    public let typeLabel: DSTypography
    public let typeTimecode: DSTypography
    public let typeTitle: DSTypography

    /// TV is dark only, so light on TV gives dark values, the same as every other output.
    public init(form: DSForm = .handheld, theme: DSTheme = .dark, motion: DSMotion = .full) {
        let resolvedTheme: DSTheme = (form == .tv && theme == .light) ? .dark : theme
        self.colorAccent = Self.colorAccentValue(resolvedTheme)
        self.colorBorderSubtle = Self.colorBorderSubtleValue(resolvedTheme)
        self.colorDynamicAccent = Self.colorDynamicAccentValue(resolvedTheme)
        self.colorDynamicOnAccent = Self.colorDynamicOnAccentValue(resolvedTheme)
        self.colorDynamicScrim = Color(.sRGB, red: 0, green: 0, blue: 0, opacity: 0.6)
        self.colorFocusRing = Self.colorFocusRingValue(resolvedTheme)
        self.colorScrim = Color(.sRGB, red: 0, green: 0, blue: 0, opacity: 0.6)
        self.colorSurfaceBase = Self.colorSurfaceBaseValue(resolvedTheme)
        self.colorSurfaceOverlay = Self.colorSurfaceOverlayValue(resolvedTheme)
        self.colorSurfaceRaised = Self.colorSurfaceRaisedValue(resolvedTheme)
        self.colorTextOnAccent = Self.colorTextOnAccentValue(resolvedTheme)
        self.colorTextPrimary = Self.colorTextPrimaryValue(resolvedTheme)
        self.colorTextSecondary = Self.colorTextSecondaryValue(resolvedTheme)
        self.focusRingWidth = Self.focusRingWidthValue(form, resolvedTheme)
        self.focusRingWidthHighContrast = Self.focusRingWidthHighContrastValue(form)
        self.focusScale = Self.focusScaleValue(form)
        self.motionDurationBase = Self.motionDurationBaseValue(motion)
        self.motionDurationFast = Self.motionDurationFastValue(motion)
        self.motionDurationScene = Self.motionDurationSceneValue(motion)
        self.motionDurationSlow = Self.motionDurationSlowValue(motion)
        self.motionEasingEmphasised = DSCurve(x1: 0.2, y1: 0, x2: 0, y2: 1.2)
        self.motionEasingEnter = DSCurve(x1: 0, y1: 0, x2: 0.2, y2: 1)
        self.motionEasingExit = DSCurve(x1: 0.4, y1: 0, x2: 1, y2: 1)
        self.motionEasingStandard = DSCurve(x1: 0.2, y1: 0, x2: 0, y2: 1)
        self.motionFocusEnter = Self.motionFocusEnterValue(motion)
        self.motionHeroCrossfade = Self.motionHeroCrossfadeValue(motion)
        self.motionRailDistance = Self.motionRailDistanceValue(form, motion)
        self.motionSheetEnter = Self.motionSheetEnterValue(motion)
        self.posterCardFocusScale = Self.posterCardFocusScaleValue(form)
        self.posterCardGap = Self.posterCardGapValue(form)
        self.posterCardRadius = 8
        self.scrubberTrackHeight = 4
        self.sizeHitMin = Self.sizeHitMinValue(form)
        self.sizeRadiusLg = 16
        self.sizeRadiusMd = 8
        self.sizeRadiusSm = 4
        self.sizeSafeAreaBlock = Self.sizeSafeAreaBlockValue(form)
        self.sizeSafeAreaInline = Self.sizeSafeAreaInlineValue(form)
        self.sizeSpaceLg = Self.sizeSpaceLgValue(form)
        self.sizeSpaceMd = Self.sizeSpaceMdValue(form)
        self.sizeSpaceSm = Self.sizeSpaceSmValue(form)
        self.sizeSpaceXl = Self.sizeSpaceXlValue(form)
        self.sizeSpaceXs = Self.sizeSpaceXsValue(form)
        self.sizeTypeBody = Self.sizeTypeBodyValue(form)
        self.sizeTypeCaption = Self.sizeTypeCaptionValue(form)
        self.sizeTypeDisplay = Self.sizeTypeDisplayValue(form)
        self.sizeTypeHeadline = Self.sizeTypeHeadlineValue(form)
        self.sizeTypeLabel = Self.sizeTypeLabelValue(form)
        self.sizeTypeTimecode = Self.sizeTypeTimecodeValue(form)
        self.sizeTypeTitle = Self.sizeTypeTitleValue(form)
        self.typeBody = Self.typeBodyValue(form)
        self.typeCaption = Self.typeCaptionValue(form)
        self.typeDisplay = Self.typeDisplayValue(form)
        self.typeHeadline = Self.typeHeadlineValue(form)
        self.typeLabel = Self.typeLabelValue(form)
        self.typeTimecode = Self.typeTimecodeValue(form)
        self.typeTitle = Self.typeTitleValue(form)
    }

    private static func colorAccentValue(_ theme: DSTheme) -> Color {
        switch theme {
        case .dark:
            return Color(.sRGB, red: 0.815686, green: 0.815686, blue: 0.815686, opacity: 1)
        case .light:
            return Color(.sRGB, red: 0.25098, green: 0.25098, blue: 0.25098, opacity: 1)
        case .highContrast:
            return Color(.sRGB, red: 1, green: 1, blue: 1, opacity: 1)
        }
    }

    private static func colorBorderSubtleValue(_ theme: DSTheme) -> Color {
        switch theme {
        case .dark:
            return Color(.sRGB, red: 0.345098, green: 0.345098, blue: 0.345098, opacity: 1)
        case .light:
            return Color(.sRGB, red: 0.690196, green: 0.690196, blue: 0.690196, opacity: 1)
        case .highContrast:
            return Color(.sRGB, red: 1, green: 1, blue: 1, opacity: 1)
        }
    }

    private static func colorDynamicAccentValue(_ theme: DSTheme) -> Color {
        switch theme {
        case .dark:
            return Color(.sRGB, red: 0.815686, green: 0.815686, blue: 0.815686, opacity: 1)
        case .light:
            return Color(.sRGB, red: 0.25098, green: 0.25098, blue: 0.25098, opacity: 1)
        case .highContrast:
            return Color(.sRGB, red: 1, green: 1, blue: 1, opacity: 1)
        }
    }

    private static func colorDynamicOnAccentValue(_ theme: DSTheme) -> Color {
        switch theme {
        case .dark:
            return Color(.sRGB, red: 0.070588, green: 0.070588, blue: 0.070588, opacity: 1)
        case .light:
            return Color(.sRGB, red: 0.960784, green: 0.960784, blue: 0.960784, opacity: 1)
        case .highContrast:
            return Color(.sRGB, red: 0, green: 0, blue: 0, opacity: 1)
        }
    }

    private static func colorFocusRingValue(_ theme: DSTheme) -> Color {
        switch theme {
        case .dark:
            return Color(.sRGB, red: 1, green: 1, blue: 1, opacity: 1)
        case .light:
            return Color(.sRGB, red: 0, green: 0, blue: 0, opacity: 1)
        case .highContrast:
            return Color(.sRGB, red: 1, green: 1, blue: 1, opacity: 1)
        }
    }

    private static func colorSurfaceBaseValue(_ theme: DSTheme) -> Color {
        switch theme {
        case .dark:
            return Color(.sRGB, red: 0.070588, green: 0.070588, blue: 0.070588, opacity: 1)
        case .light:
            return Color(.sRGB, red: 0.960784, green: 0.960784, blue: 0.960784, opacity: 1)
        case .highContrast:
            return Color(.sRGB, red: 0, green: 0, blue: 0, opacity: 1)
        }
    }

    private static func colorSurfaceOverlayValue(_ theme: DSTheme) -> Color {
        switch theme {
        case .dark:
            return Color(.sRGB, red: 0.25098, green: 0.25098, blue: 0.25098, opacity: 1)
        case .light:
            return Color(.sRGB, red: 0.909804, green: 0.909804, blue: 0.909804, opacity: 1)
        case .highContrast:
            return Color(.sRGB, red: 0, green: 0, blue: 0, opacity: 1)
        }
    }

    private static func colorSurfaceRaisedValue(_ theme: DSTheme) -> Color {
        switch theme {
        case .dark:
            return Color(.sRGB, red: 0.164706, green: 0.164706, blue: 0.164706, opacity: 1)
        case .light:
            return Color(.sRGB, red: 1, green: 1, blue: 1, opacity: 1)
        case .highContrast:
            return Color(.sRGB, red: 0, green: 0, blue: 0, opacity: 1)
        }
    }

    private static func colorTextOnAccentValue(_ theme: DSTheme) -> Color {
        switch theme {
        case .dark:
            return Color(.sRGB, red: 0.070588, green: 0.070588, blue: 0.070588, opacity: 1)
        case .light:
            return Color(.sRGB, red: 0.960784, green: 0.960784, blue: 0.960784, opacity: 1)
        case .highContrast:
            return Color(.sRGB, red: 0, green: 0, blue: 0, opacity: 1)
        }
    }

    private static func colorTextPrimaryValue(_ theme: DSTheme) -> Color {
        switch theme {
        case .dark:
            return Color(.sRGB, red: 0.960784, green: 0.960784, blue: 0.960784, opacity: 1)
        case .light:
            return Color(.sRGB, red: 0.070588, green: 0.070588, blue: 0.070588, opacity: 1)
        case .highContrast:
            return Color(.sRGB, red: 1, green: 1, blue: 1, opacity: 1)
        }
    }

    private static func colorTextSecondaryValue(_ theme: DSTheme) -> Color {
        switch theme {
        case .dark:
            return Color(.sRGB, red: 0.815686, green: 0.815686, blue: 0.815686, opacity: 1)
        case .light:
            return Color(.sRGB, red: 0.25098, green: 0.25098, blue: 0.25098, opacity: 1)
        case .highContrast:
            return Color(.sRGB, red: 1, green: 1, blue: 1, opacity: 1)
        }
    }

    private static func focusRingWidthValue(_ form: DSForm, _ theme: DSTheme) -> CGFloat {
        switch form {
        case .handheld:
            switch theme {
            case .dark:
                return 2
            case .light:
                return 2
            case .highContrast:
                return 4
            }
        case .desktop:
            switch theme {
            case .dark:
                return 2
            case .light:
                return 2
            case .highContrast:
                return 4
            }
        case .tv:
            switch theme {
            case .dark:
                return 6
            case .light:
                return 6
            case .highContrast:
                return 8
            }
        }
    }

    private static func focusRingWidthHighContrastValue(_ form: DSForm) -> CGFloat {
        switch form {
        case .handheld:
            return 4
        case .desktop:
            return 4
        case .tv:
            return 8
        }
    }

    private static func focusScaleValue(_ form: DSForm) -> Double {
        switch form {
        case .handheld:
            return 1
        case .desktop:
            return 1
        case .tv:
            return 1.08
        }
    }

    private static func motionDurationBaseValue(_ motion: DSMotion) -> TimeInterval {
        switch motion {
        case .full:
            return 0.2
        case .reduced:
            return 0
        }
    }

    private static func motionDurationFastValue(_ motion: DSMotion) -> TimeInterval {
        switch motion {
        case .full:
            return 0.12
        case .reduced:
            return 0
        }
    }

    private static func motionDurationSceneValue(_ motion: DSMotion) -> TimeInterval {
        switch motion {
        case .full:
            return 0.48
        case .reduced:
            return 0
        }
    }

    private static func motionDurationSlowValue(_ motion: DSMotion) -> TimeInterval {
        switch motion {
        case .full:
            return 0.32
        case .reduced:
            return 0
        }
    }

    private static func motionFocusEnterValue(_ motion: DSMotion) -> DSTransition {
        switch motion {
        case .full:
            return DSTransition(duration: 0.2, delay: 0, curve: DSCurve(x1: 0.2, y1: 0, x2: 0, y2: 1.2))
        case .reduced:
            return DSTransition(duration: 0, delay: 0, curve: DSCurve(x1: 0.2, y1: 0, x2: 0, y2: 1))
        }
    }

    private static func motionHeroCrossfadeValue(_ motion: DSMotion) -> DSTransition {
        switch motion {
        case .full:
            return DSTransition(duration: 0.48, delay: 0, curve: DSCurve(x1: 0.2, y1: 0, x2: 0, y2: 1))
        case .reduced:
            return DSTransition(duration: 0.12, delay: 0, curve: DSCurve(x1: 0.2, y1: 0, x2: 0, y2: 1))
        }
    }

    private static func motionRailDistanceValue(_ form: DSForm, _ motion: DSMotion) -> CGFloat {
        switch form {
        case .handheld:
            switch motion {
            case .full:
                return 24
            case .reduced:
                return 0
            }
        case .desktop:
            switch motion {
            case .full:
                return 24
            case .reduced:
                return 0
            }
        case .tv:
            switch motion {
            case .full:
                return 64
            case .reduced:
                return 0
            }
        }
    }

    private static func motionSheetEnterValue(_ motion: DSMotion) -> DSTransition {
        switch motion {
        case .full:
            return DSTransition(duration: 0.32, delay: 0, curve: DSCurve(x1: 0, y1: 0, x2: 0.2, y2: 1))
        case .reduced:
            return DSTransition(duration: 0.12, delay: 0, curve: DSCurve(x1: 0.2, y1: 0, x2: 0, y2: 1))
        }
    }

    private static func posterCardFocusScaleValue(_ form: DSForm) -> Double {
        switch form {
        case .handheld:
            return 1
        case .desktop:
            return 1
        case .tv:
            return 1.08
        }
    }

    private static func posterCardGapValue(_ form: DSForm) -> CGFloat {
        switch form {
        case .handheld:
            return 8
        case .desktop:
            return 8
        case .tv:
            return 16
        }
    }

    private static func sizeHitMinValue(_ form: DSForm) -> CGFloat {
        switch form {
        case .handheld:
            return 48
        case .desktop:
            return 24
        case .tv:
            return 64
        }
    }

    private static func sizeSafeAreaBlockValue(_ form: DSForm) -> CGFloat {
        switch form {
        case .handheld:
            return 0
        case .desktop:
            return 0
        case .tv:
            return 54
        }
    }

    private static func sizeSafeAreaInlineValue(_ form: DSForm) -> CGFloat {
        switch form {
        case .handheld:
            return 0
        case .desktop:
            return 0
        case .tv:
            return 96
        }
    }

    private static func sizeSpaceLgValue(_ form: DSForm) -> CGFloat {
        switch form {
        case .handheld:
            return 24
        case .desktop:
            return 24
        case .tv:
            return 40
        }
    }

    private static func sizeSpaceMdValue(_ form: DSForm) -> CGFloat {
        switch form {
        case .handheld:
            return 16
        case .desktop:
            return 16
        case .tv:
            return 24
        }
    }

    private static func sizeSpaceSmValue(_ form: DSForm) -> CGFloat {
        switch form {
        case .handheld:
            return 8
        case .desktop:
            return 8
        case .tv:
            return 16
        }
    }

    private static func sizeSpaceXlValue(_ form: DSForm) -> CGFloat {
        switch form {
        case .handheld:
            return 32
        case .desktop:
            return 32
        case .tv:
            return 64
        }
    }

    private static func sizeSpaceXsValue(_ form: DSForm) -> CGFloat {
        switch form {
        case .handheld:
            return 4
        case .desktop:
            return 4
        case .tv:
            return 8
        }
    }

    private static func sizeTypeBodyValue(_ form: DSForm) -> CGFloat {
        switch form {
        case .handheld:
            return 16
        case .desktop:
            return 14
        case .tv:
            return 30
        }
    }

    private static func sizeTypeCaptionValue(_ form: DSForm) -> CGFloat {
        switch form {
        case .handheld:
            return 12
        case .desktop:
            return 12
        case .tv:
            return 24
        }
    }

    private static func sizeTypeDisplayValue(_ form: DSForm) -> CGFloat {
        switch form {
        case .handheld:
            return 40
        case .desktop:
            return 40
        case .tv:
            return 72
        }
    }

    private static func sizeTypeHeadlineValue(_ form: DSForm) -> CGFloat {
        switch form {
        case .handheld:
            return 20
        case .desktop:
            return 20
        case .tv:
            return 40
        }
    }

    private static func sizeTypeLabelValue(_ form: DSForm) -> CGFloat {
        switch form {
        case .handheld:
            return 14
        case .desktop:
            return 13
        case .tv:
            return 24
        }
    }

    private static func sizeTypeTimecodeValue(_ form: DSForm) -> CGFloat {
        switch form {
        case .handheld:
            return 14
        case .desktop:
            return 14
        case .tv:
            return 28
        }
    }

    private static func sizeTypeTitleValue(_ form: DSForm) -> CGFloat {
        switch form {
        case .handheld:
            return 28
        case .desktop:
            return 28
        case .tv:
            return 48
        }
    }

    private static func typeBodyValue(_ form: DSForm) -> DSTypography {
        switch form {
        case .handheld:
            return DSTypography(family: .system, size: 16, weight: 400, lineHeightMultiple: 1.5, letterSpacing: 0)
        case .desktop:
            return DSTypography(family: .system, size: 14, weight: 400, lineHeightMultiple: 1.5, letterSpacing: 0)
        case .tv:
            return DSTypography(family: .system, size: 30, weight: 400, lineHeightMultiple: 1.5, letterSpacing: 0)
        }
    }

    private static func typeCaptionValue(_ form: DSForm) -> DSTypography {
        switch form {
        case .handheld:
            return DSTypography(family: .system, size: 12, weight: 400, lineHeightMultiple: 1.5, letterSpacing: 0)
        case .desktop:
            return DSTypography(family: .system, size: 12, weight: 400, lineHeightMultiple: 1.5, letterSpacing: 0)
        case .tv:
            return DSTypography(family: .system, size: 24, weight: 400, lineHeightMultiple: 1.5, letterSpacing: 0)
        }
    }

    private static func typeDisplayValue(_ form: DSForm) -> DSTypography {
        switch form {
        case .handheld:
            return DSTypography(family: .system, size: 40, weight: 700, lineHeightMultiple: 1.2, letterSpacing: 0)
        case .desktop:
            return DSTypography(family: .system, size: 40, weight: 700, lineHeightMultiple: 1.2, letterSpacing: 0)
        case .tv:
            return DSTypography(family: .system, size: 72, weight: 700, lineHeightMultiple: 1.2, letterSpacing: 0)
        }
    }

    private static func typeHeadlineValue(_ form: DSForm) -> DSTypography {
        switch form {
        case .handheld:
            return DSTypography(family: .system, size: 20, weight: 500, lineHeightMultiple: 1.2, letterSpacing: 0)
        case .desktop:
            return DSTypography(family: .system, size: 20, weight: 500, lineHeightMultiple: 1.2, letterSpacing: 0)
        case .tv:
            return DSTypography(family: .system, size: 40, weight: 500, lineHeightMultiple: 1.2, letterSpacing: 0)
        }
    }

    private static func typeLabelValue(_ form: DSForm) -> DSTypography {
        switch form {
        case .handheld:
            return DSTypography(family: .system, size: 14, weight: 500, lineHeightMultiple: 1.5, letterSpacing: 0)
        case .desktop:
            return DSTypography(family: .system, size: 13, weight: 500, lineHeightMultiple: 1.5, letterSpacing: 0)
        case .tv:
            return DSTypography(family: .system, size: 24, weight: 500, lineHeightMultiple: 1.5, letterSpacing: 0)
        }
    }

    private static func typeTimecodeValue(_ form: DSForm) -> DSTypography {
        switch form {
        case .handheld:
            return DSTypography(family: .system, size: 14, weight: 400, lineHeightMultiple: 1.5, letterSpacing: 0)
        case .desktop:
            return DSTypography(family: .system, size: 14, weight: 400, lineHeightMultiple: 1.5, letterSpacing: 0)
        case .tv:
            return DSTypography(family: .system, size: 28, weight: 400, lineHeightMultiple: 1.5, letterSpacing: 0)
        }
    }

    private static func typeTitleValue(_ form: DSForm) -> DSTypography {
        switch form {
        case .handheld:
            return DSTypography(family: .system, size: 28, weight: 700, lineHeightMultiple: 1.2, letterSpacing: 0)
        case .desktop:
            return DSTypography(family: .system, size: 28, weight: 700, lineHeightMultiple: 1.2, letterSpacing: 0)
        case .tv:
            return DSTypography(family: .system, size: 48, weight: 700, lineHeightMultiple: 1.2, letterSpacing: 0)
        }
    }
}
