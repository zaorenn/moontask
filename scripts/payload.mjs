// Gathers what the installer puts on a PC:  node scripts/payload.mjs <folder with moontask.exe> <out folder>
import { copyFileSync, existsSync, mkdirSync, rmSync } from 'node:fs';
import { join } from 'node:path';

const [from, out] = process.argv.slice(2);
if (!from || !out) { console.error('usage: node scripts/payload.mjs <built> <out>'); process.exit(2); }
rmSync(out, { recursive: true, force: true });
mkdirSync(out, { recursive: true });
if (!existsSync(join(from, 'moontask.exe'))) { console.error(`moontask.exe is not in ${from}`); process.exit(1); }
copyFileSync(join(from, 'moontask.exe'), join(out, 'moontask.exe'));
copyFileSync('LICENSE', join(out, 'LICENSE.txt'));
copyFileSync('THIRD-PARTY-NOTICES.txt', join(out, 'THIRD-PARTY-NOTICES.txt'));
