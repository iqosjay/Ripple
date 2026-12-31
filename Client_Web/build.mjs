import { execFileSync } from 'node:child_process';
import { cp, mkdir, writeFile } from 'node:fs/promises';
import { fileURLToPath } from 'node:url';
import { join } from 'node:path';
import { build } from 'esbuild';

const root = fileURLToPath(new URL('.', import.meta.url));
const compiler = process.env.RIPPLE_RLC || join(root, '../target/release', process.platform === 'win32' ? 'rlc.exe' : 'rlc');
const schema = JSON.parse(execFileSync(compiler, ['compile', join(root, '../Protocol/ripple/v1'), '--target', 'json']));
const { layer, types } = schema;
if (layer !== 1 || !types.Platform.members.some(m => m.name === 'web' && m.tag === 6)) {
  throw Error('Expected Ripple Layer 1 with Web platform 6');
}
// Bind directly to the compiler output so there is no second list of constructor IDs.
await mkdir(join(root, '.generated'), { recursive: true });
await writeFile(join(root, '.generated/schema.js'), 'export default ' + JSON.stringify({ layer, types }) + ';\n');
await cp(join(root, 'public'), join(root, 'dist'), {
  recursive: true, filter: name => !name.endsWith('.js')
});
await build({
  absWorkingDir: root, entryPoints: ['public/app.js'], bundle: true, format: 'esm',
  platform: 'browser', target: 'es2022', outfile: 'dist/app.js', minify: true, legalComments: 'eof'
});
console.log('Ripple Web · RL layer', layer, '·', Object.keys(types).length, 'types');
