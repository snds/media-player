// Generated. Do not edit.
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

public struct DSCurve: Sendable, Equatable { public let x1, y1, x2, y2: Double }

public struct DSTransition: Sendable {
    public let duration: TimeInterval, delay: TimeInterval, curve: DSCurve
    public var animation: Animation {
        Animation.timingCurve(curve.x1, curve.y1, curve.x2, curve.y2, duration: duration).delay(delay)
    }
}

public struct DSTokens: Sendable {
    /// Light is not offered on TV (plans/07 section 4.3).
    public static func isAllowed(theme: DSTheme, form: DSForm) -> Bool { !(theme == .light && form == .tv) }

    public let colorPaletteInk700: Color
    public let colorPaletteInk800: Color
    public let colorPaletteInk900: Color
    public let colorPalettePaper50: Color
    public let colorPalettePaper100: Color
    public let colorPalettePaper900: Color
    public let colorPaletteEmber400: Color
    public let colorPaletteEmber500: Color
    public let colorPaletteEmber600: Color
    public let colorPalettePureWhite: Color
    public let colorPalettePureBlack: Color
    public let colorPalettePureYellow: Color
    public let colorPaletteTranslucentScrim: Color
    public let colorSurfaceRaised: Color
    public let colorTextPrimary: Color
    public let colorAccent: Color
    public let colorScrim: Color
    public let colorFocusRing: Color
    public let colorDynamicAccent: Color
    public let motionDurationInstant: TimeInterval
    public let motionDurationFast: TimeInterval
    public let motionDurationSlow: TimeInterval
    public let motionEasingStandard: DSCurve
    public let motionFocusEnter: DSTransition
    public let motionRailDistance: CGFloat
    public let sizeSpacingCard: CGFloat
    public let sizeTypeBody: CGFloat
    public let sizeHitMin: CGFloat
    public let focusRingWidth: CGFloat
    public let focusScale: Double
    public let posterCardFocusScale: Double
    public let posterCardRadius: CGFloat
    public let posterCardGap: CGFloat

    public init(form: DSForm = .handheld, theme: DSTheme = .dark, motion: DSMotion = .full) {
        colorPaletteInk700 = Color(.sRGB, red: 44/255, green: 39/255, blue: 35/255, opacity: 1)
        colorPaletteInk800 = Color(.sRGB, red: 31/255, green: 27/255, blue: 24/255, opacity: 1)
        colorPaletteInk900 = Color(.sRGB, red: 20/255, green: 17/255, blue: 15/255, opacity: 1)
        colorPalettePaper50 = Color(.sRGB, red: 250/255, green: 247/255, blue: 242/255, opacity: 1)
        colorPalettePaper100 = Color(.sRGB, red: 240/255, green: 234/255, blue: 224/255, opacity: 1)
        colorPalettePaper900 = Color(.sRGB, red: 26/255, green: 23/255, blue: 20/255, opacity: 1)
        colorPaletteEmber400 = Color(.sRGB, red: 242/255, green: 136/255, blue: 75/255, opacity: 1)
        colorPaletteEmber500 = Color(.sRGB, red: 229/255, green: 106/255, blue: 44/255, opacity: 1)
        colorPaletteEmber600 = Color(.sRGB, red: 185/255, green: 78/255, blue: 26/255, opacity: 1)
        colorPalettePureWhite = Color(.sRGB, red: 255/255, green: 255/255, blue: 255/255, opacity: 1)
        colorPalettePureBlack = Color(.sRGB, red: 0/255, green: 0/255, blue: 0/255, opacity: 1)
        colorPalettePureYellow = Color(.sRGB, red: 255/255, green: 229/255, blue: 0/255, opacity: 1)
        colorPaletteTranslucentScrim = Color(.sRGB, red: 20/255, green: 18/255, blue: 16/255, opacity: 0.72)
        switch theme {
        case .dark: colorSurfaceRaised = Color(.sRGB, red: 31/255, green: 27/255, blue: 24/255, opacity: 1)
        case .light: colorSurfaceRaised = Color(.sRGB, red: 240/255, green: 234/255, blue: 224/255, opacity: 1)
        case .highContrast: colorSurfaceRaised = Color(.sRGB, red: 0/255, green: 0/255, blue: 0/255, opacity: 1)
        }
        switch theme {
        case .dark: colorTextPrimary = Color(.sRGB, red: 250/255, green: 247/255, blue: 242/255, opacity: 1)
        case .light: colorTextPrimary = Color(.sRGB, red: 26/255, green: 23/255, blue: 20/255, opacity: 1)
        case .highContrast: colorTextPrimary = Color(.sRGB, red: 255/255, green: 255/255, blue: 255/255, opacity: 1)
        }
        switch theme {
        case .dark: colorAccent = Color(.sRGB, red: 229/255, green: 106/255, blue: 44/255, opacity: 1)
        case .light: colorAccent = Color(.sRGB, red: 185/255, green: 78/255, blue: 26/255, opacity: 1)
        case .highContrast: colorAccent = Color(.sRGB, red: 255/255, green: 229/255, blue: 0/255, opacity: 1)
        }
        colorScrim = Color(.sRGB, red: 20/255, green: 18/255, blue: 16/255, opacity: 0.72)
        switch theme {
        case .dark: colorFocusRing = Color(.sRGB, red: 250/255, green: 247/255, blue: 242/255, opacity: 1)
        case .light: colorFocusRing = Color(.sRGB, red: 20/255, green: 17/255, blue: 15/255, opacity: 1)
        case .highContrast: colorFocusRing = Color(.sRGB, red: 255/255, green: 229/255, blue: 0/255, opacity: 1)
        }
        switch theme {
        case .dark: colorDynamicAccent = Color(.sRGB, red: 229/255, green: 106/255, blue: 44/255, opacity: 1)
        case .light: colorDynamicAccent = Color(.sRGB, red: 185/255, green: 78/255, blue: 26/255, opacity: 1)
        case .highContrast: colorDynamicAccent = Color(.sRGB, red: 255/255, green: 229/255, blue: 0/255, opacity: 1)
        }
        motionDurationInstant = TimeInterval(0)
        motionDurationFast = TimeInterval(0.12)
        motionDurationSlow = TimeInterval(0.32)
        motionEasingStandard = DSCurve(x1: 0.2, y1: 0, x2: 0, y2: 1)
        switch motion {
        case .full: motionFocusEnter = DSTransition(duration: 0.12, delay: 0, curve: DSCurve(x1: 0.2, y1: 0, x2: 0, y2: 1))
        case .reduced: motionFocusEnter = DSTransition(duration: 0, delay: 0, curve: DSCurve(x1: 0.2, y1: 0, x2: 0, y2: 1))
        }
        switch (form, motion) {
        case (.handheld, .full): motionRailDistance = CGFloat(24)
        case (.handheld, .reduced): motionRailDistance = CGFloat(0)
        case (.desktop, .full): motionRailDistance = CGFloat(24)
        case (.desktop, .reduced): motionRailDistance = CGFloat(0)
        case (.tv, .full): motionRailDistance = CGFloat(64)
        case (.tv, .reduced): motionRailDistance = CGFloat(0)
        }
        switch form {
        case .handheld: sizeSpacingCard = CGFloat(12)
        case .desktop: sizeSpacingCard = CGFloat(16)
        case .tv: sizeSpacingCard = CGFloat(32)
        }
        switch form {
        case .handheld: sizeTypeBody = CGFloat(16)
        case .desktop: sizeTypeBody = CGFloat(16)
        case .tv: sizeTypeBody = CGFloat(28)
        }
        switch form {
        case .handheld: sizeHitMin = CGFloat(44)
        case .desktop: sizeHitMin = CGFloat(32)
        case .tv: sizeHitMin = CGFloat(96)
        }
        switch (form, theme) {
        case (.handheld, .dark): focusRingWidth = CGFloat(2)
        case (.handheld, .light): focusRingWidth = CGFloat(2)
        case (.handheld, .highContrast): focusRingWidth = CGFloat(4)
        case (.desktop, .dark): focusRingWidth = CGFloat(2)
        case (.desktop, .light): focusRingWidth = CGFloat(2)
        case (.desktop, .highContrast): focusRingWidth = CGFloat(4)
        case (.tv, .dark): focusRingWidth = CGFloat(6)
        case (.tv, .highContrast): focusRingWidth = CGFloat(4)
        default: focusRingWidth = CGFloat(2)
        }
        switch form {
        case .handheld: focusScale = Double(1)
        case .desktop: focusScale = Double(1)
        case .tv: focusScale = Double(1.08)
        }
        switch form {
        case .handheld: posterCardFocusScale = Double(1)
        case .desktop: posterCardFocusScale = Double(1)
        case .tv: posterCardFocusScale = Double(1.08)
        }
        posterCardRadius = CGFloat(8)
        switch form {
        case .handheld: posterCardGap = CGFloat(12)
        case .desktop: posterCardGap = CGFloat(16)
        case .tv: posterCardGap = CGFloat(32)
        }
    }
}
