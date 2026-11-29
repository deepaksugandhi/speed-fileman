import sys, json
path, edits_path = sys.argv[1], sys.argv[2]
raw = open(path, 'rb').read().decode('utf-8')
crlf = '\r\n' in raw
text = raw.replace('\r\n', '\n')
edits = json.load(open(edits_path, encoding='utf-8'))
for old, new in edits:
    n = text.count(old)
    if n != 1:
        print('ANCHOR COUNT', n, repr(old[:90])); sys.exit(1)
    text = text.replace(old, new, 1)
if crlf: text = text.replace('\n', '\r\n')
open(path, 'wb').write(text.encode('utf-8'))
print('ok', path, 'crlf' if crlf else 'lf', len(edits))
