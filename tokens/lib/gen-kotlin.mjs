// Generates the ds-tokens Kotlin source. Written by us because Style Dictionary's stock Kotlin output
// was wrong for DTCG 2025.10 values (spikes/design-tokens/RESULT.md).
import { GENERATED_NOTE, camel, constant, dependencyTree, pascal } from './table.mjs';
import { colorToArgbHex, dimensionToPoints, roundFloat, wholeMs } from './units.mjs';

const float = (n) => `${roundFloat(n)}f`;

export function kotlinFamily(families) {
  const first = families[0];
  if (first === 'system-ui') return 'FontFamily.Default';
  if (first === 'sans-serif') return 'FontFamily.SansSerif';
  if (first === 'serif') return 'FontFamily.Serif';
  if (first === 'monospace') return 'FontFamily.Monospace';
  // A named family needs font resources in the module. Fail loudly rather than quietly use the default.
  throw new Error(`Font family "${first}" has no Kotlin mapping. Add font resources to ds-tokens (DS-006) first.`);
}

export function kotlinValue(type, v) {
  switch (type) {
    case 'color':
      return `Color(0x${colorToArgbHex(v)})`;
    case 'dimension':
      return `${float(dimensionToPoints(v))}.dp`;
    case 'duration':
      return String(wholeMs(v));
    case 'number':
      return float(v);
    case 'fontWeight':
      return `FontWeight(${v})`;
    case 'cubicBezier':
      return `CubicBezierEasing(${v.map(float).join(', ')})`;
    case 'fontFamily':
      return kotlinFamily(v);
    case 'transition':
      return `DSTransition(${wholeMs(v.durationMs)}, ${wholeMs(v.delayMs)}, ${kotlinValue('cubicBezier', v.easing)})`;
    case 'typography': {
      const size = dimensionToPoints(v.fontSize);
      return `TextStyle(fontFamily = ${kotlinFamily(v.fontFamily)}, fontSize = ${float(size)}.sp, fontWeight = FontWeight(${v.fontWeight}), lineHeight = ${float(size * v.lineHeight)}.sp, letterSpacing = ${float(dimensionToPoints(v.letterSpacing))}.sp)`;
    }
    default:
      throw new Error(`No Kotlin output for ${type}`);
  }
}

const KOTLIN_TYPE = {
  color: 'Color',
  dimension: 'Dp',
  duration: 'Int',
  number: 'Float',
  fontWeight: 'FontWeight',
  cubicBezier: 'Easing',
  fontFamily: 'FontFamily',
  transition: 'DSTransition',
  typography: 'TextStyle',
};

function emitWhen(node, indent) {
  if (typeof node === 'string') return node;
  const rows = node.cases.map(([c, sub]) => `${indent}  DS${pascal(node.axis)}.${constant(c)} -> ${emitWhen(sub, indent + '  ')}`);
  return `when (${node.axis}) {\n${rows.join('\n')}\n${indent}}`;
}

// One private function per mode-dependent token keeps dsTokens() under the JVM's 64 KB method limit
// at real token volume. An exhaustive when means a new mode is a compile error, not a silent default.
function kotlinResolver(table, t) {
  const params = t.deps.map((a) => `${a}: DS${pascal(a)}`).join(', ');
  const tree = dependencyTree(table, t, (v) => kotlinValue(t.type, v));
  return `private fun ${t.name}Value(${params}): ${KOTLIN_TYPE[t.type]} = ${emitWhen(tree, '')}`;
}

export function generateKotlin(table) {
  const enums = table.axes.map((a) => `enum class DS${pascal(a)} { ${table.contexts[a].map(constant).join(', ')} }`);
  const args = table.axes.map((a) => `  ${a}: DS${pascal(a)} = DS${pascal(a)}.${constant(table.defaults[a])},`);
  return `${GENERATED_NOTE.map((l) => `// ${l}`).join('\n')}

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

${enums.join('\n')}

data class DSTransition(val durationMillis: Int, val delayMillis: Int, val easing: Easing) {
  fun <T> spec(): TweenSpec<T> = tween(durationMillis, delayMillis, easing)
}

data class DSTokens(
${table.tokens.map((t) => `${t.description ? `  /** ${t.description} */\n` : ''}  val ${t.name}: ${KOTLIN_TYPE[t.type]},`).join('\n')}
)

/** TV is dark only, so light on TV gives dark values, the same as every other output. */
fun dsTokens(
${args.join('\n')}
): DSTokens {
  val resolvedTheme = if (form == DSForm.TV && theme == DSTheme.LIGHT) DSTheme.DARK else theme
  return DSTokens(
${table.tokens
  .map((t) => {
    if (!t.deps.length) return `    ${t.name} = ${dependencyTree(table, t, (v) => kotlinValue(t.type, v))},`;
    const callArgs = t.deps.map((a) => (a === 'theme' ? 'resolvedTheme' : a)).join(', ');
    return `    ${t.name} = ${t.name}Value(${callArgs}),`;
  })
  .join('\n')}
  )
}

${table.tokens
  .filter((t) => t.deps.length)
  .map((t) => kotlinResolver(table, t))
  .join('\n\n')}
`;
}
