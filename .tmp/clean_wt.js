
const fs = require('fs');
const W = process.argv[2];
const dp = W + '/crates/rf-app/src/dock_page.rs';
let L = fs.readFileSync(dp, 'utf8').split('\n');
const f = L.findIndex(l => l.startsWith('pub(crate) fn while_turkish'));
let s = f; while (s > 0 && (L[s - 1].startsWith('#[') || L[s - 1].startsWith('///'))) s--;
const e = L.findIndex((l, i) => i > f && l === '}');
L.splice(s, e - s + 1);
L = L.join('\n').replace(/\n\n\n+/g, '\n\n').replace(/, while_turkish\}/, '}').replace(/, while_turkish, /, ', ').split('\n');
fs.writeFileSync(dp, L.join('\n'));
for (const p of ['desktop_page.rs', 'dock/parts.rs']) {
  const fp = W + '/crates/rf-app/src/' + p;
  const t = fs.readFileSync(fp, 'utf8').split('\n').filter(l => l !== '    use crate::dock_page::while_turkish;');
  fs.writeFileSync(fp, t.join('\n'));
}
console.log('done', f, s, e);
