import js from '@eslint/js';
import solid from 'eslint-plugin-solid/configs/typescript';
import tseslint from 'typescript-eslint';
import noUiFrameworks from './tooling/eslint/no-ui-frameworks.js';

export default tseslint.config(
  { ignores: ['**/dist/**', '**/node_modules/**'] },
  js.configs.recommended,
  ...tseslint.configs.recommended,
  { files: ['**/*.{ts,tsx}'], ...solid },
  {
    // WEB-005: one UI paradigm. This applies to every file, tests and tooling included.
    plugins: { local: { rules: { 'no-ui-frameworks': noUiFrameworks } } },
    rules: { 'local/no-ui-frameworks': 'error' },
  },
);
