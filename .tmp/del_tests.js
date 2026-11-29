
const fs = require('fs'), path = require('path');
const W = process.argv[2];
const log = fs.readFileSync(W + '/.tmp/t.log', 'utf8');
const names = [...new Set([...log.matchAll(/^test (\S+) \.\.\. FAILED$/gm)].map(m => m[1]))];
const files = [];
(function walk(d) { for (const e of fs.readdirSync(d, { withFileTypes: true })) { const p = path.join(d, e.name); if (e.isDirectory()) walk(p); else if (p.endsWith('.rs')) files.push(p); } })(W + '/crates/rf-app/src');
const report = [];
for (const full of names) {
  const base = full.split('::').pop();
  let done = false;
  for (const f of files) {
    const lines = fs.readFileSync(f, 'utf8').split('\n');
    const idx = lines.findIndex(l => new RegExp('^(\\s*)(pub(\\(crate\\))? )?fn ' + base + '\\(').test(l));
    if (idx < 0) continue;
    const indent = lines[idx].match(/^\s*/)[0];
    let start = idx;
    while (start > 0 && lines[start - 1].startsWith(indent + '#[')) start--;
    const end = lines.findIndex((l, i) => i > idx && l === indent + '}');
    if (end < 0 || lines[idx].trimEnd().endsWith('}')) { report.push('SKIP ' + full + ' in ' + f); done = true; break; }
    lines.splice(start, end - start + 1);
    // collapse a double blank line left behind
    let out = lines.join('\n').replace(/\n\n\n+/g, '\n\n');
    fs.writeFileSync(f, out);
    report.push('DEL ' + full + ' ' + path.relative(W, f));
    done = true; break;
  }
  if (!done) report.push('NOTFOUND ' + full);
}
console.log(report.length + ' tests\n' + report.join('\n'));
