// Generates the DSTokens Swift source. Written by us because Style Dictionary's stock Swift output
// was wrong for DTCG 2025.10 values (spikes/design-tokens/RESULT.md).
import { GENERATED_NOTE, camel, dependencyTree, pascal } from './table.mjs';
import { dimensionToPoints, msToSeconds, roundFloat } from './units.mjs';

const num = (n) => String(roundFloat(n));

export function swiftFamily(families) {
  const first = families[0];
  if (first === 'system-ui' || first === 'sans-serif') return '.system';
  if (['serif', 'monospace', 'cursive', 'fantasy'].includes(first)) {
    throw new Error(`Generic family "${first}" has no Swift mapping yet.`);
  }
  return `.named(${JSON.stringify(first)})`;
}

export function swiftValue(type, v) {
  switch (type) {
    case 'color':
      return `Color(.sRGB, red: ${roundFloat(v.r / 255)}, green: ${roundFloat(v.g / 255)}, blue: ${roundFloat(v.b / 255)}, opacity: ${v.a})`;
    case 'dimension':
      return num(dimensionToPoints(v));
    case 'duration':
      return num(msToSeconds(v));
    case 'number':
      return num(v);
    case 'fontWeight':
      return String(v);
    case 'cubicBezier':
      return `DSCurve(x1: ${v[0]}, y1: ${v[1]}, x2: ${v[2]}, y2: ${v[3]})`;
    case 'fontFamily':
      return swiftFamily(v);
    case 'transition':
      return `DSTransition(duration: ${num(msToSeconds(v.durationMs))}, delay: ${num(msToSeconds(v.delayMs))}, curve: ${swiftValue('cubicBezier', v.easing)})`;
    case 'typography':
      return `DSTypography(family: ${swiftFamily(v.fontFamily)}, size: ${num(dimensionToPoints(v.fontSize))}, weight: ${v.fontWeight}, lineHeightMultiple: ${v.lineHeight}, letterSpacing: ${num(dimensionToPoints(v.letterSpacing))})`;
    default:
      throw new Error(`No Swift output for ${type}`);
  }
}

const SWIFT_TYPE = {
  color: 'Color',
  dimension: 'CGFloat',
  duration: 'TimeInterval',
  number: 'Double',
  fontWeight: 'Int',
  cubicBezier: 'DSCurve',
  fontFamily: 'DSFontFamily',
  transition: 'DSTransition',
  typography: 'DSTypography',
};

function emitSwitch(node, indent) {
  if (typeof node === 'string') return `${indent}return ${node}`;
  const cases = node.cases.flatMap(([c, sub]) => [`${indent}case .${camel(c)}:`, emitSwitch(sub, indent + '    ')]);
  return [`${indent}switch ${node.axis} {`, ...cases, `${indent}}`].join('\n');
}

// One private function per mode-dependent token keeps the Swift type checker fast at real token volume.
function swiftResolver(table, t) {
  const params = t.deps.map((a) => `_ ${a}: DS${pascal(a)}`).join(', ');
  const tree = dependencyTree(table, t, (v) => swiftValue(t.type, v));
  return `    private static func ${t.name}Value(${params}) -> ${SWIFT_TYPE[t.type]} {\n${emitSwitch(tree, '        ')}\n    }`;
}

export function generateSwift(table) {
  const enums = table.axes.map((a) => {
    const cases = table.contexts[a].map((c) => `    case ${camel(c)}${camel(c) !== c ? ` = "${c}"` : ''}`);
    return `public enum DS${pascal(a)}: String, CaseIterable, Sendable {\n${cases.join('\n')}\n}`;
  });
  const dynamicTokens = table.tokens.filter((t) => t.deps.length);
  const initArgs = table.axes.map((a) => `${a}: DS${pascal(a)} = .${camel(table.defaults[a])}`).join(', ');
  return `${GENERATED_NOTE.map((l) => `// ${l}`).join('\n')}

import SwiftUI

${enums.join('\n\n')}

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

    /// Extra space between lines, for \`.lineSpacing(_:)\`. SwiftUI fonts have no line height of their own.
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
${table.tokens.map((t) => `${t.description ? `    /// ${t.description}\n` : ''}    public let ${t.name}: ${SWIFT_TYPE[t.type]}`).join('\n')}

    /// TV is dark only, so light on TV gives dark values, the same as every other output.
    public init(${initArgs}) {
        let resolvedTheme: DSTheme = (form == .tv && theme == .light) ? .dark : theme
${table.tokens
  .map((t) => {
    if (!t.deps.length) return `        self.${t.name} = ${dependencyTree(table, t, (v) => swiftValue(t.type, v))}`;
    return `        self.${t.name} = Self.${t.name}Value(${t.deps.map((a) => (a === 'theme' ? 'resolvedTheme' : a)).join(', ')})`;
  })
  .join('\n')}
    }

${dynamicTokens.map((t) => swiftResolver(table, t)).join('\n\n')}
}
`;
}
