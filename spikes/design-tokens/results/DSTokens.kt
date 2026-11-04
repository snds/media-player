// Generated. Do not edit.
package ds.tokens

import androidx.compose.animation.core.CubicBezierEasing
import androidx.compose.animation.core.Easing
import androidx.compose.animation.core.tween
import androidx.compose.animation.core.TweenSpec
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp

enum class DSForm { HANDHELD, DESKTOP, TV }
enum class DSTheme { DARK, LIGHT, HIGH_CONTRAST }
enum class DSMotion { FULL, REDUCED }

data class DSTransition(val durationMillis: Int, val delayMillis: Int, val easing: Easing) {
  fun <T> spec(): TweenSpec<T> = tween(durationMillis, delayMillis, easing)
}

data class DSTokens(
  val colorPaletteInk700: Color,
  val colorPaletteInk800: Color,
  val colorPaletteInk900: Color,
  val colorPalettePaper50: Color,
  val colorPalettePaper100: Color,
  val colorPalettePaper900: Color,
  val colorPaletteEmber400: Color,
  val colorPaletteEmber500: Color,
  val colorPaletteEmber600: Color,
  val colorPalettePureWhite: Color,
  val colorPalettePureBlack: Color,
  val colorPalettePureYellow: Color,
  val colorPaletteTranslucentScrim: Color,
  val colorSurfaceRaised: Color,
  val colorTextPrimary: Color,
  val colorAccent: Color,
  val colorScrim: Color,
  val colorFocusRing: Color,
  val colorDynamicAccent: Color,
  val motionDurationInstant: Int,
  val motionDurationFast: Int,
  val motionDurationSlow: Int,
  val motionEasingStandard: Easing,
  val motionFocusEnter: DSTransition,
  val motionRailDistance: Dp,
  val sizeSpacingCard: Dp,
  val sizeTypeBody: Dp,
  val sizeHitMin: Dp,
  val focusRingWidth: Dp,
  val focusScale: Float,
  val posterCardFocusScale: Float,
  val posterCardRadius: Dp,
  val posterCardGap: Dp,
)

/** Light is not offered on TV (plans/07 section 4.3). */
fun isAllowed(theme: DSTheme, form: DSForm): Boolean = !(theme == DSTheme.LIGHT && form == DSForm.TV)

fun dsTokens(
  form: DSForm = DSForm.HANDHELD,
  theme: DSTheme = DSTheme.DARK,
  motion: DSMotion = DSMotion.FULL,
): DSTokens = DSTokens(
    colorPaletteInk700 = Color(0xFF2C2723),
    colorPaletteInk800 = Color(0xFF1F1B18),
    colorPaletteInk900 = Color(0xFF14110F),
    colorPalettePaper50 = Color(0xFFFAF7F2),
    colorPalettePaper100 = Color(0xFFF0EAE0),
    colorPalettePaper900 = Color(0xFF1A1714),
    colorPaletteEmber400 = Color(0xFFF2884B),
    colorPaletteEmber500 = Color(0xFFE56A2C),
    colorPaletteEmber600 = Color(0xFFB94E1A),
    colorPalettePureWhite = Color(0xFFFFFFFF),
    colorPalettePureBlack = Color(0xFF000000),
    colorPalettePureYellow = Color(0xFFFFE500),
    colorPaletteTranslucentScrim = Color(0xB8141210),
    colorSurfaceRaised = when {
      theme == DSTheme.DARK -> Color(0xFF1F1B18)
      theme == DSTheme.LIGHT -> Color(0xFFF0EAE0)
      theme == DSTheme.HIGH_CONTRAST -> Color(0xFF000000)
      else -> Color(0xFF1F1B18)
    },
    colorTextPrimary = when {
      theme == DSTheme.DARK -> Color(0xFFFAF7F2)
      theme == DSTheme.LIGHT -> Color(0xFF1A1714)
      theme == DSTheme.HIGH_CONTRAST -> Color(0xFFFFFFFF)
      else -> Color(0xFFFAF7F2)
    },
    colorAccent = when {
      theme == DSTheme.DARK -> Color(0xFFE56A2C)
      theme == DSTheme.LIGHT -> Color(0xFFB94E1A)
      theme == DSTheme.HIGH_CONTRAST -> Color(0xFFFFE500)
      else -> Color(0xFFE56A2C)
    },
    colorScrim = Color(0xB8141210),
    colorFocusRing = when {
      theme == DSTheme.DARK -> Color(0xFFFAF7F2)
      theme == DSTheme.LIGHT -> Color(0xFF14110F)
      theme == DSTheme.HIGH_CONTRAST -> Color(0xFFFFE500)
      else -> Color(0xFFFAF7F2)
    },
    colorDynamicAccent = when {
      theme == DSTheme.DARK -> Color(0xFFE56A2C)
      theme == DSTheme.LIGHT -> Color(0xFFB94E1A)
      theme == DSTheme.HIGH_CONTRAST -> Color(0xFFFFE500)
      else -> Color(0xFFE56A2C)
    },
    motionDurationInstant = 0,
    motionDurationFast = 120,
    motionDurationSlow = 320,
    motionEasingStandard = CubicBezierEasing(0.2f, 0f, 0f, 1f),
    motionFocusEnter = when {
      motion == DSMotion.FULL -> DSTransition(120, 0, CubicBezierEasing(0.2f, 0f, 0f, 1f))
      motion == DSMotion.REDUCED -> DSTransition(0, 0, CubicBezierEasing(0.2f, 0f, 0f, 1f))
      else -> DSTransition(120, 0, CubicBezierEasing(0.2f, 0f, 0f, 1f))
    },
    motionRailDistance = when {
      form == DSForm.HANDHELD && motion == DSMotion.FULL -> 24f.dp
      form == DSForm.HANDHELD && motion == DSMotion.REDUCED -> 0f.dp
      form == DSForm.DESKTOP && motion == DSMotion.FULL -> 24f.dp
      form == DSForm.DESKTOP && motion == DSMotion.REDUCED -> 0f.dp
      form == DSForm.TV && motion == DSMotion.FULL -> 64f.dp
      form == DSForm.TV && motion == DSMotion.REDUCED -> 0f.dp
      else -> 24f.dp
    },
    sizeSpacingCard = when {
      form == DSForm.HANDHELD -> 12f.dp
      form == DSForm.DESKTOP -> 16f.dp
      form == DSForm.TV -> 32f.dp
      else -> 12f.dp
    },
    sizeTypeBody = when {
      form == DSForm.HANDHELD -> 16f.dp
      form == DSForm.DESKTOP -> 16f.dp
      form == DSForm.TV -> 28f.dp
      else -> 16f.dp
    },
    sizeHitMin = when {
      form == DSForm.HANDHELD -> 44f.dp
      form == DSForm.DESKTOP -> 32f.dp
      form == DSForm.TV -> 96f.dp
      else -> 44f.dp
    },
    focusRingWidth = when {
      form == DSForm.HANDHELD && theme == DSTheme.DARK -> 2f.dp
      form == DSForm.HANDHELD && theme == DSTheme.LIGHT -> 2f.dp
      form == DSForm.HANDHELD && theme == DSTheme.HIGH_CONTRAST -> 4f.dp
      form == DSForm.DESKTOP && theme == DSTheme.DARK -> 2f.dp
      form == DSForm.DESKTOP && theme == DSTheme.LIGHT -> 2f.dp
      form == DSForm.DESKTOP && theme == DSTheme.HIGH_CONTRAST -> 4f.dp
      form == DSForm.TV && theme == DSTheme.DARK -> 6f.dp
      form == DSForm.TV && theme == DSTheme.HIGH_CONTRAST -> 4f.dp
      else -> 2f.dp
    },
    focusScale = when {
      form == DSForm.HANDHELD -> 1f
      form == DSForm.DESKTOP -> 1f
      form == DSForm.TV -> 1.08f
      else -> 1f
    },
    posterCardFocusScale = when {
      form == DSForm.HANDHELD -> 1f
      form == DSForm.DESKTOP -> 1f
      form == DSForm.TV -> 1.08f
      else -> 1f
    },
    posterCardRadius = 8f.dp,
    posterCardGap = when {
      form == DSForm.HANDHELD -> 12f.dp
      form == DSForm.DESKTOP -> 16f.dp
      form == DSForm.TV -> 32f.dp
      else -> 12f.dp
    },
)
