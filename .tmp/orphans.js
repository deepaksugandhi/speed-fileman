
const fs = require('fs'), path = require('path');
const root = process.argv[2] + '/crates/rf-app/src';
const files = [];
(function walk(d) { for (const e of fs.readdirSync(d, { withFileTypes: true })) { const p = path.join(d, e.name); if (e.isDirectory()) walk(p); else if (p.endsWith('.rs')) files.push(p); } })(root);
const fixed = [];
for (const f of files) {
  const L = fs.readFileSync(f, 'utf8').split('\n');
  const out = [];
  let changed = false;
  for (let i = 0; i < L.length; i++) {
    const m = L[i].match(/^(\s*)\/\/\/(?!\/)/);
    if (m) {
      // find next non-doc line
      let j = i; while (j < L.length && /^\s*\/\/\//.test(L[j])) j++;
      if (j < L.length && L[j].trim() === '}') { fixed.push(path.relative(process.argv[2], f) + ':' + (i + 1)); i = j - 1; changed = true; continue; }
    }
    out.push(L[i]);
  }
  if (changed) fs.writeFileSync(f, out.join('\n').replace(/\n\n\n+/g, '\n\n'));
}
console.log(fixed.join('\n') || 'none');
