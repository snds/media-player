// WEB-005: the web app has one UI paradigm, Solid. ESLint's stock no-restricted-imports misses require(),
// dynamic import() and type imports, so this rule covers every way of reaching a package.

/** Exact names, and "name/anything". */
export const BANNED_PACKAGES = [
  'react', 'react-dom', 'preact', 'inferno', 'vue', 'nuxt', 'svelte', 'next', 'gatsby', 'remix',
  'jquery', 'zepto', 'cash-dom', 'lit', 'lit-html', 'lit-element', 'stencil', 'mithril', 'hyperapp',
  'alpinejs', 'htmx.org', 'backbone', 'knockout', 'ember-source', 'angular', 'qwik', 'marko', 'riot',
];

/** Scoped packages and framework bindings, such as @ark-ui/react or @tanstack/vue-query. */
export const BANNED_PATTERNS = [
  /^@angular\//, /^@vue\//, /^@preact\//, /^@sveltejs\//, /^@builder\.io\/qwik/, /^@stencil\//, /^@remix-run\//,
  /^@emotion\/react/, /^@lit\//, /^@types\/(react|jquery)/,
  // A package name segment that is exactly a framework name: react-router, @ark-ui/react, @x/vue-thing.
  /(^|\/|-)(react|preact|vue|svelte|angular|jquery)(-|\/|$)/,
];

export function isBannedPackage(source) {
  if (typeof source !== 'string' || source.startsWith('.') || source.startsWith('/')) return false;
  // Bare package name, without a subpath, except scoped names keep their scope.
  const parts = source.split('/');
  const name = source.startsWith('@') ? parts.slice(0, 2).join('/') : parts[0];
  if (BANNED_PACKAGES.includes(name)) return true;
  return BANNED_PATTERNS.some((p) => p.test(name));
}

export default {
  meta: {
    type: 'problem',
    docs: { description: 'Ban a second UI framework; the web app uses Solid only (WEB-005).' },
    schema: [],
    messages: {
      banned: '"{{source}}" is a UI framework or binding. The web app uses Solid only (WEB-005). Use a Solid or framework-free package.',
    },
  },
  create(context) {
    const check = (node, source) => {
      if (isBannedPackage(source)) context.report({ node, messageId: 'banned', data: { source } });
    };
    const fromSource = (node) => {
      if (node.source) check(node, node.source.value);
    };
    return {
      ImportDeclaration: fromSource,
      ExportNamedDeclaration: fromSource,
      ExportAllDeclaration: fromSource,
      ImportExpression(node) {
        if (node.source.type === 'Literal') check(node, node.source.value);
      },
      TSImportEqualsDeclaration(node) {
        if (node.moduleReference.type === 'TSExternalModuleReference') check(node, node.moduleReference.expression.value);
      },
      TSImportType(node) {
        const arg = node.source ?? node.argument;
        check(node, arg?.literal?.value ?? arg?.value);
      },
      CallExpression(node) {
        const [first] = node.arguments;
        const isRequire = node.callee.type === 'Identifier' && node.callee.name === 'require';
        if (isRequire && first?.type === 'Literal') check(node, first.value);
      },
    };
  },
};
