
const fs = require('fs');
const W = process.argv[2];
const targets = [['crates/rf-app/src/open_rules_page.rs', 301], ['crates/rf-app/src/snip/notice.rs', 224], ['crates/rf-app/src/settings_view.rs', 4028], ['crates/rf-app/src/settings_view.rs', 4043]];
const byFile = {};
for (const [f, l] of targets) (byFile[f] = byFile[f] || []).push(l);
for (const f of Object.keys(byFile)) {
  let L = fs.readFileSync(W + '/' + f, 'utf8').split('\n');
  // delete from the bottom up so the line numbers stay valid
  for (const ln of byFile[f].sort((a, b) => b - a)) {
    const idx = ln - 1;
    const indent = L[idx].match(/^\s*/)[0];
    if (!L[idx].trim().startsWith('fn ')) { console.log('NOT FN', f, ln, L[idx]); continue; }
    let start = idx;
    while (start > 0 && (L[start - 1].startsWith(indent + '#[') || L[start - 1].startsWith(indent + '///'))) start--;
    const end = L.findIndex((l, i) => i > idx && l === indent + '}');
    if (end < 0) { console.log('NO END', f, ln); continue; }
    L.splice(start, end - start + 1);
    console.log('deleted', f, ln, 'lines', end - start + 1);
  }
  fs.writeFileSync(W + '/' + f, L.join('\n').replace(/\n\n\n+/g, '\n\n'));
}
