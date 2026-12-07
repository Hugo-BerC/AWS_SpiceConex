import react from '@vitejs/plugin-react';
import type { Plugin } from 'vite';
import { defineConfig } from 'vitest/config';

/**
 * B60. The Tauri window sets `freezePrototype: true`, so `Object.prototype` is frozen before any page
 * script runs. @xterm/xterm 6.0.0 contains a compiled TypeScript namespace that does
 * `ns.toString = fn` on a plain object. With a frozen prototype that assignment throws in strict mode
 * (the inherited `toString` is read-only) and the whole UI fails to start.
 *
 * The fix keeps the freeze and defines the property on the object itself, which a frozen prototype
 * does not prevent. The rewrite is limited to the one xterm file and to exactly one match. If a later
 * xterm version changes the code, the build fails loudly here and this plugin is removed or updated.
 * The built bundle is checked under a frozen prototype by `npm run e2e` (tests/e2e).
 */
export function xtermFrozenPrototype(): Plugin {
  const target = /[\\/]@xterm[\\/]xterm[\\/]lib[\\/]xterm\.mjs$/;
  const assignment = /\b([A-Za-z_$][\w$]*)\.toString=([A-Za-z_$][\w$]*);/g;
  return {
    name: 'spiceconex-xterm-frozen-prototype',
    enforce: 'pre',
    transform(code, id) {
      const file = id.split('?')[0] ?? id;
      if (!target.test(file)) return null;
      const matches = code.match(assignment) ?? [];
      if (matches.length !== 1) {
        throw new Error(
          `xterm frozen-prototype patch: expected exactly 1 \`x.toString=f;\` assignment, found ${String(matches.length)}. ` +
            'xterm.js changed: re-check B60 and update or remove this plugin.',
        );
      }
      return {
        code: code.replace(
          assignment,
          (_m, obj: string, fn: string) =>
            `Object.defineProperty(${obj},"toString",{value:${fn},writable:true,configurable:true,enumerable:true});`,
        ),
        map: null,
      };
    },
  };
}

export default defineConfig({
  plugins: [xtermFrozenPrototype(), react()],
  test: {
    globals: true,
    environment: 'jsdom',
    setupFiles: ['./src/test-setup.ts'],
    include: ['src/**/*.test.{ts,tsx}'],
  },
});
