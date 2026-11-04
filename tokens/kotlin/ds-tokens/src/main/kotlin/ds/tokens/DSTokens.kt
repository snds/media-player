// GENERATED FILE. Do not edit by hand.
// Source: tokens/src. Rebuild with: pnpm --dir tokens run build
// PLACEHOLDER VALUES. Neutral stand-ins until DS-003 to DS-006 settle the visual direction.

package ds.tokens

import androidx.compose.animation.core.CubicBezierEasing
import androidx.compose.animation.core.Easing
import androidx.compose.animation.core.TweenSpec
import androidx.compose.animation.core.tween
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp

enum class DSForm { HANDHELD, DESKTOP, TV }
enum class DSTheme { DARK, LIGHT, HIGH_CONTRAST }
enum class DSMotion { FULL, REDUCED }

data class DSTransition(val durationMillis: Int, val delayMillis: Int, val easing: Easing) {
  fun <T> spec(): TweenSpec<T> = tween(durationMillis, delayMillis, easing)
}

data class DSTokens(
  val colorAccent: Color,
  val colorBorderSubtle: Color,
  /** Fallback only. Filled at runtime from artwork. */
  val colorDynamicAccent: Color,
  /** Fallback only. Filled at runtime from artwork. */
  val colorDynamicOnAccent: Color,
  /** Fallback only. Filled at runtime from artwork. */
  val colorDynamicScrim: Color,
  val colorFocusRing: Color,
  val colorScrim: Color,
  val colorSurfaceBase: Color,
  val colorSurfaceOverlay: Color,
  val colorSurfaceRaised: Color,
  val colorTextOnAccent: Color,
  val colorTextPrimary: Color,
  val colorTextSecondary: Color,
  val focusRingWidth: Dp,
  val focusRingWidthHighContrast: Dp,
  val focusScale: Float,
  val motionDurationBase: Int,
  val motionDurationFast: Int,
  val motionDurationScene: Int,
  val motionDurationSlow: Int,
  val motionEasingEmphasised: Easing,
  val motionEasingEnter: Easing,
  val motionEasingExit: Easing,
  val motionEasingStandard: Easing,
  val motionFocusEnter: DSTransition,
  val motionHeroCrossfade: DSTransition,
  val motionRailDistance: Dp,
  val motionSheetEnter: DSTransition,
  val posterCardFocusScale: Float,
  val posterCardGap: Dp,
  val posterCardRadius: Dp,
  val scrubberTrackHeight: Dp,
  val sizeHitMin: Dp,
  val sizeRadiusLg: Dp,
  val sizeRadiusMd: Dp,
  val sizeRadiusSm: Dp,
  val sizeSafeAreaBlock: Dp,
  val sizeSafeAreaInline: Dp,
  val sizeSpaceLg: Dp,
  val sizeSpaceMd: Dp,
  val sizeSpaceSm: Dp,
  val sizeSpaceXl: Dp,
  val sizeSpaceXs: Dp,
  val sizeTypeBody: Dp,
  val sizeTypeCaption: Dp,
  val sizeTypeDisplay: Dp,
  val sizeTypeHeadline: Dp,
  val sizeTypeLabel: Dp,
  val sizeTypeTimecode: Dp,
  val sizeTypeTitle: Dp,
  val typeBody: TextStyle,
  val typeCaption: TextStyle,
  val typeDisplay: TextStyle,
  val typeHeadline: TextStyle,
  val typeLabel: TextStyle,
  val typeTimecode: TextStyle,
  val typeTitle: TextStyle,
)

/** TV is dark only, so light on TV gives dark values, the same as every other output. */
fun dsTokens(
  form: DSForm = DSForm.HANDHELD,
  theme: DSTheme = DSTheme.DARK,
  motion: DSMotion = DSMotion.FULL,
): DSTokens {
  val resolvedTheme = if (form == DSForm.TV && theme == DSTheme.LIGHT) DSTheme.DARK else theme
  return DSTokens(
    colorAccent = colorAccentValue(resolvedTheme),
    colorBorderSubtle = colorBorderSubtleValue(resolvedTheme),
    colorDynamicAccent = colorDynamicAccentValue(resolvedTheme),
    colorDynamicOnAccent = colorDynamicOnAccentValue(resolvedTheme),
    colorDynamicScrim = Color(0x99000000),
    colorFocusRing = colorFocusRingValue(resolvedTheme),
    colorScrim = Color(0x99000000),
    colorSurfaceBase = colorSurfaceBaseValue(resolvedTheme),
    colorSurfaceOverlay = colorSurfaceOverlayValue(resolvedTheme),
    colorSurfaceRaised = colorSurfaceRaisedValue(resolvedTheme),
    colorTextOnAccent = colorTextOnAccentValue(resolvedTheme),
    colorTextPrimary = colorTextPrimaryValue(resolvedTheme),
    colorTextSecondary = colorTextSecondaryValue(resolvedTheme),
    focusRingWidth = focusRingWidthValue(form, resolvedTheme),
    focusRingWidthHighContrast = focusRingWidthHighContrastValue(form),
    focusScale = focusScaleValue(form),
    motionDurationBase = motionDurationBaseValue(motion),
    motionDurationFast = motionDurationFastValue(motion),
    motionDurationScene = motionDurationSceneValue(motion),
    motionDurationSlow = motionDurationSlowValue(motion),
    motionEasingEmphasised = CubicBezierEasing(0.2f, 0f, 0f, 1.2f),
    motionEasingEnter = CubicBezierEasing(0f, 0f, 0.2f, 1f),
    motionEasingExit = CubicBezierEasing(0.4f, 0f, 1f, 1f),
    motionEasingStandard = CubicBezierEasing(0.2f, 0f, 0f, 1f),
    motionFocusEnter = motionFocusEnterValue(motion),
    motionHeroCrossfade = motionHeroCrossfadeValue(motion),
    motionRailDistance = motionRailDistanceValue(form, motion),
    motionSheetEnter = motionSheetEnterValue(motion),
    posterCardFocusScale = posterCardFocusScaleValue(form),
    posterCardGap = posterCardGapValue(form),
    posterCardRadius = 8f.dp,
    scrubberTrackHeight = 4f.dp,
    sizeHitMin = sizeHitMinValue(form),
    sizeRadiusLg = 16f.dp,
    sizeRadiusMd = 8f.dp,
    sizeRadiusSm = 4f.dp,
    sizeSafeAreaBlock = sizeSafeAreaBlockValue(form),
    sizeSafeAreaInline = sizeSafeAreaInlineValue(form),
    sizeSpaceLg = sizeSpaceLgValue(form),
    sizeSpaceMd = sizeSpaceMdValue(form),
    sizeSpaceSm = sizeSpaceSmValue(form),
    sizeSpaceXl = sizeSpaceXlValue(form),
    sizeSpaceXs = sizeSpaceXsValue(form),
    sizeTypeBody = sizeTypeBodyValue(form),
    sizeTypeCaption = sizeTypeCaptionValue(form),
    sizeTypeDisplay = sizeTypeDisplayValue(form),
    sizeTypeHeadline = sizeTypeHeadlineValue(form),
    sizeTypeLabel = sizeTypeLabelValue(form),
    sizeTypeTimecode = sizeTypeTimecodeValue(form),
    sizeTypeTitle = sizeTypeTitleValue(form),
    typeBody = typeBodyValue(form),
    typeCaption = typeCaptionValue(form),
    typeDisplay = typeDisplayValue(form),
    typeHeadline = typeHeadlineValue(form),
    typeLabel = typeLabelValue(form),
    typeTimecode = typeTimecodeValue(form),
    typeTitle = typeTitleValue(form),
  )
}

private fun colorAccentValue(theme: DSTheme): Color = when (theme) {
  DSTheme.DARK -> Color(0xFFD0D0D0)
  DSTheme.LIGHT -> Color(0xFF404040)
  DSTheme.HIGH_CONTRAST -> Color(0xFFFFFFFF)
}

private fun colorBorderSubtleValue(theme: DSTheme): Color = when (theme) {
  DSTheme.DARK -> Color(0xFF585858)
  DSTheme.LIGHT -> Color(0xFFB0B0B0)
  DSTheme.HIGH_CONTRAST -> Color(0xFFFFFFFF)
}

private fun colorDynamicAccentValue(theme: DSTheme): Color = when (theme) {
  DSTheme.DARK -> Color(0xFFD0D0D0)
  DSTheme.LIGHT -> Color(0xFF404040)
  DSTheme.HIGH_CONTRAST -> Color(0xFFFFFFFF)
}

private fun colorDynamicOnAccentValue(theme: DSTheme): Color = when (theme) {
  DSTheme.DARK -> Color(0xFF121212)
  DSTheme.LIGHT -> Color(0xFFF5F5F5)
  DSTheme.HIGH_CONTRAST -> Color(0xFF000000)
}

private fun colorFocusRingValue(theme: DSTheme): Color = when (theme) {
  DSTheme.DARK -> Color(0xFFFFFFFF)
  DSTheme.LIGHT -> Color(0xFF000000)
  DSTheme.HIGH_CONTRAST -> Color(0xFFFFFFFF)
}

private fun colorSurfaceBaseValue(theme: DSTheme): Color = when (theme) {
  DSTheme.DARK -> Color(0xFF121212)
  DSTheme.LIGHT -> Color(0xFFF5F5F5)
  DSTheme.HIGH_CONTRAST -> Color(0xFF000000)
}

private fun colorSurfaceOverlayValue(theme: DSTheme): Color = when (theme) {
  DSTheme.DARK -> Color(0xFF404040)
  DSTheme.LIGHT -> Color(0xFFE8E8E8)
  DSTheme.HIGH_CONTRAST -> Color(0xFF000000)
}

private fun colorSurfaceRaisedValue(theme: DSTheme): Color = when (theme) {
  DSTheme.DARK -> Color(0xFF2A2A2A)
  DSTheme.LIGHT -> Color(0xFFFFFFFF)
  DSTheme.HIGH_CONTRAST -> Color(0xFF000000)
}

private fun colorTextOnAccentValue(theme: DSTheme): Color = when (theme) {
  DSTheme.DARK -> Color(0xFF121212)
  DSTheme.LIGHT -> Color(0xFFF5F5F5)
  DSTheme.HIGH_CONTRAST -> Color(0xFF000000)
}

private fun colorTextPrimaryValue(theme: DSTheme): Color = when (theme) {
  DSTheme.DARK -> Color(0xFFF5F5F5)
  DSTheme.LIGHT -> Color(0xFF121212)
  DSTheme.HIGH_CONTRAST -> Color(0xFFFFFFFF)
}

private fun colorTextSecondaryValue(theme: DSTheme): Color = when (theme) {
  DSTheme.DARK -> Color(0xFFD0D0D0)
  DSTheme.LIGHT -> Color(0xFF404040)
  DSTheme.HIGH_CONTRAST -> Color(0xFFFFFFFF)
}

private fun focusRingWidthValue(form: DSForm, theme: DSTheme): Dp = when (form) {
  DSForm.HANDHELD -> when (theme) {
    DSTheme.DARK -> 2f.dp
    DSTheme.LIGHT -> 2f.dp
    DSTheme.HIGH_CONTRAST -> 4f.dp
  }
  DSForm.DESKTOP -> when (theme) {
    DSTheme.DARK -> 2f.dp
    DSTheme.LIGHT -> 2f.dp
    DSTheme.HIGH_CONTRAST -> 4f.dp
  }
  DSForm.TV -> when (theme) {
    DSTheme.DARK -> 6f.dp
    DSTheme.LIGHT -> 6f.dp
    DSTheme.HIGH_CONTRAST -> 8f.dp
  }
}

private fun focusRingWidthHighContrastValue(form: DSForm): Dp = when (form) {
  DSForm.HANDHELD -> 4f.dp
  DSForm.DESKTOP -> 4f.dp
  DSForm.TV -> 8f.dp
}

private fun focusScaleValue(form: DSForm): Float = when (form) {
  DSForm.HANDHELD -> 1f
  DSForm.DESKTOP -> 1f
  DSForm.TV -> 1.08f
}

private fun motionDurationBaseValue(motion: DSMotion): Int = when (motion) {
  DSMotion.FULL -> 200
  DSMotion.REDUCED -> 0
}

private fun motionDurationFastValue(motion: DSMotion): Int = when (motion) {
  DSMotion.FULL -> 120
  DSMotion.REDUCED -> 0
}

private fun motionDurationSceneValue(motion: DSMotion): Int = when (motion) {
  DSMotion.FULL -> 480
  DSMotion.REDUCED -> 0
}

private fun motionDurationSlowValue(motion: DSMotion): Int = when (motion) {
  DSMotion.FULL -> 320
  DSMotion.REDUCED -> 0
}

private fun motionFocusEnterValue(motion: DSMotion): DSTransition = when (motion) {
  DSMotion.FULL -> DSTransition(200, 0, CubicBezierEasing(0.2f, 0f, 0f, 1.2f))
  DSMotion.REDUCED -> DSTransition(0, 0, CubicBezierEasing(0.2f, 0f, 0f, 1f))
}

private fun motionHeroCrossfadeValue(motion: DSMotion): DSTransition = when (motion) {
  DSMotion.FULL -> DSTransition(480, 0, CubicBezierEasing(0.2f, 0f, 0f, 1f))
  DSMotion.REDUCED -> DSTransition(120, 0, CubicBezierEasing(0.2f, 0f, 0f, 1f))
}

private fun motionRailDistanceValue(form: DSForm, motion: DSMotion): Dp = when (form) {
  DSForm.HANDHELD -> when (motion) {
    DSMotion.FULL -> 24f.dp
    DSMotion.REDUCED -> 0f.dp
  }
  DSForm.DESKTOP -> when (motion) {
    DSMotion.FULL -> 24f.dp
    DSMotion.REDUCED -> 0f.dp
  }
  DSForm.TV -> when (motion) {
    DSMotion.FULL -> 64f.dp
    DSMotion.REDUCED -> 0f.dp
  }
}

private fun motionSheetEnterValue(motion: DSMotion): DSTransition = when (motion) {
  DSMotion.FULL -> DSTransition(320, 0, CubicBezierEasing(0f, 0f, 0.2f, 1f))
  DSMotion.REDUCED -> DSTransition(120, 0, CubicBezierEasing(0.2f, 0f, 0f, 1f))
}

private fun posterCardFocusScaleValue(form: DSForm): Float = when (form) {
  DSForm.HANDHELD -> 1f
  DSForm.DESKTOP -> 1f
  DSForm.TV -> 1.08f
}

private fun posterCardGapValue(form: DSForm): Dp = when (form) {
  DSForm.HANDHELD -> 8f.dp
  DSForm.DESKTOP -> 8f.dp
  DSForm.TV -> 16f.dp
}

private fun sizeHitMinValue(form: DSForm): Dp = when (form) {
  DSForm.HANDHELD -> 48f.dp
  DSForm.DESKTOP -> 24f.dp
  DSForm.TV -> 64f.dp
}

private fun sizeSafeAreaBlockValue(form: DSForm): Dp = when (form) {
  DSForm.HANDHELD -> 0f.dp
  DSForm.DESKTOP -> 0f.dp
  DSForm.TV -> 54f.dp
}

private fun sizeSafeAreaInlineValue(form: DSForm): Dp = when (form) {
  DSForm.HANDHELD -> 0f.dp
  DSForm.DESKTOP -> 0f.dp
  DSForm.TV -> 96f.dp
}

private fun sizeSpaceLgValue(form: DSForm): Dp = when (form) {
  DSForm.HANDHELD -> 24f.dp
  DSForm.DESKTOP -> 24f.dp
  DSForm.TV -> 40f.dp
}

private fun sizeSpaceMdValue(form: DSForm): Dp = when (form) {
  DSForm.HANDHELD -> 16f.dp
  DSForm.DESKTOP -> 16f.dp
  DSForm.TV -> 24f.dp
}

private fun sizeSpaceSmValue(form: DSForm): Dp = when (form) {
  DSForm.HANDHELD -> 8f.dp
  DSForm.DESKTOP -> 8f.dp
  DSForm.TV -> 16f.dp
}

private fun sizeSpaceXlValue(form: DSForm): Dp = when (form) {
  DSForm.HANDHELD -> 32f.dp
  DSForm.DESKTOP -> 32f.dp
  DSForm.TV -> 64f.dp
}

private fun sizeSpaceXsValue(form: DSForm): Dp = when (form) {
  DSForm.HANDHELD -> 4f.dp
  DSForm.DESKTOP -> 4f.dp
  DSForm.TV -> 8f.dp
}

private fun sizeTypeBodyValue(form: DSForm): Dp = when (form) {
  DSForm.HANDHELD -> 16f.dp
  DSForm.DESKTOP -> 14f.dp
  DSForm.TV -> 30f.dp
}

private fun sizeTypeCaptionValue(form: DSForm): Dp = when (form) {
  DSForm.HANDHELD -> 12f.dp
  DSForm.DESKTOP -> 12f.dp
  DSForm.TV -> 24f.dp
}

private fun sizeTypeDisplayValue(form: DSForm): Dp = when (form) {
  DSForm.HANDHELD -> 40f.dp
  DSForm.DESKTOP -> 40f.dp
  DSForm.TV -> 72f.dp
}

private fun sizeTypeHeadlineValue(form: DSForm): Dp = when (form) {
  DSForm.HANDHELD -> 20f.dp
  DSForm.DESKTOP -> 20f.dp
  DSForm.TV -> 40f.dp
}

private fun sizeTypeLabelValue(form: DSForm): Dp = when (form) {
  DSForm.HANDHELD -> 14f.dp
  DSForm.DESKTOP -> 13f.dp
  DSForm.TV -> 24f.dp
}

private fun sizeTypeTimecodeValue(form: DSForm): Dp = when (form) {
  DSForm.HANDHELD -> 14f.dp
  DSForm.DESKTOP -> 14f.dp
  DSForm.TV -> 28f.dp
}

private fun sizeTypeTitleValue(form: DSForm): Dp = when (form) {
  DSForm.HANDHELD -> 28f.dp
  DSForm.DESKTOP -> 28f.dp
  DSForm.TV -> 48f.dp
}

private fun typeBodyValue(form: DSForm): TextStyle = when (form) {
  DSForm.HANDHELD -> TextStyle(fontFamily = FontFamily.Default, fontSize = 16f.sp, fontWeight = FontWeight(400), lineHeight = 24f.sp, letterSpacing = 0f.sp)
  DSForm.DESKTOP -> TextStyle(fontFamily = FontFamily.Default, fontSize = 14f.sp, fontWeight = FontWeight(400), lineHeight = 21f.sp, letterSpacing = 0f.sp)
  DSForm.TV -> TextStyle(fontFamily = FontFamily.Default, fontSize = 30f.sp, fontWeight = FontWeight(400), lineHeight = 45f.sp, letterSpacing = 0f.sp)
}

private fun typeCaptionValue(form: DSForm): TextStyle = when (form) {
  DSForm.HANDHELD -> TextStyle(fontFamily = FontFamily.Default, fontSize = 12f.sp, fontWeight = FontWeight(400), lineHeight = 18f.sp, letterSpacing = 0f.sp)
  DSForm.DESKTOP -> TextStyle(fontFamily = FontFamily.Default, fontSize = 12f.sp, fontWeight = FontWeight(400), lineHeight = 18f.sp, letterSpacing = 0f.sp)
  DSForm.TV -> TextStyle(fontFamily = FontFamily.Default, fontSize = 24f.sp, fontWeight = FontWeight(400), lineHeight = 36f.sp, letterSpacing = 0f.sp)
}

private fun typeDisplayValue(form: DSForm): TextStyle = when (form) {
  DSForm.HANDHELD -> TextStyle(fontFamily = FontFamily.Default, fontSize = 40f.sp, fontWeight = FontWeight(700), lineHeight = 48f.sp, letterSpacing = 0f.sp)
  DSForm.DESKTOP -> TextStyle(fontFamily = FontFamily.Default, fontSize = 40f.sp, fontWeight = FontWeight(700), lineHeight = 48f.sp, letterSpacing = 0f.sp)
  DSForm.TV -> TextStyle(fontFamily = FontFamily.Default, fontSize = 72f.sp, fontWeight = FontWeight(700), lineHeight = 86.4f.sp, letterSpacing = 0f.sp)
}

private fun typeHeadlineValue(form: DSForm): TextStyle = when (form) {
  DSForm.HANDHELD -> TextStyle(fontFamily = FontFamily.Default, fontSize = 20f.sp, fontWeight = FontWeight(500), lineHeight = 24f.sp, letterSpacing = 0f.sp)
  DSForm.DESKTOP -> TextStyle(fontFamily = FontFamily.Default, fontSize = 20f.sp, fontWeight = FontWeight(500), lineHeight = 24f.sp, letterSpacing = 0f.sp)
  DSForm.TV -> TextStyle(fontFamily = FontFamily.Default, fontSize = 40f.sp, fontWeight = FontWeight(500), lineHeight = 48f.sp, letterSpacing = 0f.sp)
}

private fun typeLabelValue(form: DSForm): TextStyle = when (form) {
  DSForm.HANDHELD -> TextStyle(fontFamily = FontFamily.Default, fontSize = 14f.sp, fontWeight = FontWeight(500), lineHeight = 21f.sp, letterSpacing = 0f.sp)
  DSForm.DESKTOP -> TextStyle(fontFamily = FontFamily.Default, fontSize = 13f.sp, fontWeight = FontWeight(500), lineHeight = 19.5f.sp, letterSpacing = 0f.sp)
  DSForm.TV -> TextStyle(fontFamily = FontFamily.Default, fontSize = 24f.sp, fontWeight = FontWeight(500), lineHeight = 36f.sp, letterSpacing = 0f.sp)
}

private fun typeTimecodeValue(form: DSForm): TextStyle = when (form) {
  DSForm.HANDHELD -> TextStyle(fontFamily = FontFamily.Default, fontSize = 14f.sp, fontWeight = FontWeight(400), lineHeight = 21f.sp, letterSpacing = 0f.sp)
  DSForm.DESKTOP -> TextStyle(fontFamily = FontFamily.Default, fontSize = 14f.sp, fontWeight = FontWeight(400), lineHeight = 21f.sp, letterSpacing = 0f.sp)
  DSForm.TV -> TextStyle(fontFamily = FontFamily.Default, fontSize = 28f.sp, fontWeight = FontWeight(400), lineHeight = 42f.sp, letterSpacing = 0f.sp)
}

private fun typeTitleValue(form: DSForm): TextStyle = when (form) {
  DSForm.HANDHELD -> TextStyle(fontFamily = FontFamily.Default, fontSize = 28f.sp, fontWeight = FontWeight(700), lineHeight = 33.6f.sp, letterSpacing = 0f.sp)
  DSForm.DESKTOP -> TextStyle(fontFamily = FontFamily.Default, fontSize = 28f.sp, fontWeight = FontWeight(700), lineHeight = 33.6f.sp, letterSpacing = 0f.sp)
  DSForm.TV -> TextStyle(fontFamily = FontFamily.Default, fontSize = 48f.sp, fontWeight = FontWeight(700), lineHeight = 57.6f.sp, letterSpacing = 0f.sp)
}
