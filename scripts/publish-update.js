#!/usr/bin/env node
// One-command update publisher (same idea as tlaunchmt's scripts/publish-update.js, with Velopack in place of electron-updater):
//   node scripts/publish-update.js ["release notes"] [--important] [--skip-build] [--dry-run]
// 1. builds the release exes (unless --skip-build) and packs them with vpk,
// 2. first downloads the feed's newest full package so vpk can write a DELTA package against it,
// 3. uploads only the new files to the VPS folder that installer.rs::FEED points at, the manifest (releases.win.json) last,
//    so a half-uploaded release is never offered; then removes files the manifest no longer lists.
// Installed copies then download the delta packages only (a full package only when the deltas are not the smaller download).
// Version: [workspace.package] version in Cargo.toml. Host/key: scripts/publish-update.config.json (see the .example file).
const fs = require('fs'), os = require('os'), path = require('path')
const { execFileSync, spawnSync } = require('child_process')

const ROOT = path.join(__dirname, '..')
const args = process.argv.slice(2)
const important = args.includes('--important')
const skipBuild = args.includes('--skip-build')
const dryRun = args.includes('--dry-run')
const notes = args.find((a) => !a.startsWith('--')) || ''
const KEEP_VERSIONS = 10 // the feed lists this many releases; older copies fall back to a full package

const cfg = JSON.parse(fs.readFileSync(path.join(__dirname, 'publish-update.config.json'), 'utf8'))
const key = (cfg.keyPath || '~/.ssh/id_rsa').replace(/^~/, os.homedir())
const target = `${cfg.user}@${cfg.host}`
const FEED = cfg.feedUrl.replace(/\/?$/, '/')
const REMOTE = cfg.remoteDir
const VPK = fs.existsSync(path.join(os.homedir(), '.dotnet/tools/vpk.exe')) ? path.join(os.homedir(), '.dotnet/tools/vpk.exe') : 'vpk'

const version = fs.readFileSync(path.join(ROOT, 'Cargo.toml'), 'utf8').match(/^version\s*=\s*"([^"]+)"/m)[1]
const TARGET = process.env.CARGO_TARGET_DIR || path.join(ROOT, 'target') // set it to build beside a running copy (its exe is locked)
const run = (cmd, a, opts = {}) => execFileSync(cmd, a, { stdio: 'inherit', cwd: ROOT, ...opts })
const ssh = (c) => execFileSync('ssh', ['-i', key, target, c], { stdio: ['ignore', 'pipe', 'inherit'] }).toString()
const scp = (cwd, file, remote) => execFileSync('scp', ['-i', key, file, `${target}:${remote}`], { cwd, stdio: 'inherit' }) // relative names: scp reads "E:\\.." as host:path

const publish = path.join(ROOT, '.tmp/publish'), out = path.join(ROOT, '.tmp/Releases')
fs.rmSync(publish, { recursive: true, force: true }); fs.rmSync(out, { recursive: true, force: true })
fs.mkdirSync(publish, { recursive: true }); fs.mkdirSync(out, { recursive: true })

if (!skipBuild) run('cargo', ['build', '--release', '-p', 'rf-app', '-p', 'rf-dialog', '-p', 'rf-shellguard'])
for (const f of ['speedfileman.exe', 'directlook.exe', 'rustyfiles-shellguard.exe', 'rustyfiles_dialog.dll'])
  fs.copyFileSync(path.join(TARGET, 'release', f), path.join(publish, f))
fs.copyFileSync(path.join(ROOT, 'LICENSE'), path.join(publish, 'LICENSE'))

console.log('Fetching the newest published package (the base for the delta)...')
const dl = spawnSync(VPK, ['download', 'http', '--url', FEED, '-o', out], { stdio: 'inherit' })
if (dl.status !== 0) console.log('(no earlier release on the feed: this one is packed without a delta)')

const notesFile = path.join(ROOT, '.tmp/release-notes.md')
fs.writeFileSync(notesFile, (important ? '<!-- rustyfiles: important -->\n' : '') + (notes || `Speed Fileman ${version}`) + '\n')
run(VPK, ['pack', '-u', 'speedfileman', '-v', version, '-p', publish, '-o', out, '-e', 'speedfileman.exe', '--packTitle', 'Speed Fileman',
  '--packAuthors', 'Speed Fileman (based on RustyFiles by Özer Güzel)', '-i', 'crates/rf-app/assets/rustyfiles.ico',
  '-s', 'crates/rf-app/assets/splash.gif', '--splashProgressColor', '#ff6a1a', '--releaseNotes', notesFile])

const local = JSON.parse(fs.readFileSync(path.join(out, 'releases.win.json'), 'utf8'))
const delta = local.Assets.find((a) => a.Version === version && a.Type === 'Delta')
console.log(delta ? `Delta package: ${delta.FileName} (~${(delta.Size / 1048576).toFixed(1)} MB)` : 'No delta package (first release, or nothing to diff against).')
if (dryRun) { console.log('Dry run: packed into .tmp/Releases, nothing uploaded.'); process.exit(0) }

// merge with what the feed already lists, so clients several versions behind still find their delta chain
let remote = { Assets: [] }
try { remote = JSON.parse(ssh(`cat ${REMOTE}/releases.win.json`)) } catch { console.log('(no manifest on the VPS yet)') }
const byName = new Map()
for (const a of [...remote.Assets, ...local.Assets]) byName.set(a.FileName, a)
const vkey = (v) => v.split(/[-+]/)[0].split('.').map(Number)
const cmp = (a, b) => { const x = vkey(a), y = vkey(b); for (let i = 0; i < 3; i++) if ((x[i] || 0) !== (y[i] || 0)) return (x[i] || 0) - (y[i] || 0); return 0 }
const versions = [...new Set([...byName.values()].map((a) => a.Version))].sort(cmp).slice(-KEEP_VERSIONS)
const assets = [...byName.values()].filter((a) => versions.includes(a.Version)).sort((a, b) => cmp(a.Version, b.Version) || (a.Type === 'Full' ? -1 : 1))

ssh(`mkdir -p ${REMOTE}`)
const files = fs.readdirSync(out).filter((f) => /\.nupkg$|Setup\.exe$|Portable\.zip$/.test(f))
for (const f of files) {
  console.log(`Uploading ${f} (~${Math.round(fs.statSync(path.join(out, f)).size / 1048576)} MB)...`)
  scp(out, f, `${REMOTE}/${f}.part`) // temp name, then rename: a half-uploaded file is never served
  ssh(`mv -f ${REMOTE}/${f}.part ${REMOTE}/${f}`)
}
const tmp = fs.mkdtempSync(path.join(os.tmpdir(), 'publish-'))
fs.writeFileSync(path.join(tmp, 'releases.win.json'), JSON.stringify({ Assets: assets }))
scp(tmp, 'releases.win.json', `${REMOTE}/releases.win.json.part`)
ssh(`mv -f ${REMOTE}/releases.win.json.part ${REMOTE}/releases.win.json`) // last: now the release is live
fs.rmSync(tmp, { recursive: true, force: true })

// remove packages the manifest no longer lists (the installers and the manifest stay)
const keep = new Set([...assets.map((a) => a.FileName), 'releases.win.json', ...files.filter((f) => !f.endsWith('.nupkg'))])
for (const f of ssh(`ls ${REMOTE}`).split('\n').filter((f) => f.endsWith('.nupkg') && !keep.has(f))) { console.log('Removing old ' + f); ssh(`rm -f ${REMOTE}/${f}`) }

;(async () => {
const res = await fetch(FEED + 'releases.win.json')
const live = res.ok ? (await res.json()).Assets.some((a) => a.Version === version) : false
console.log(live ? `\nPublished v${version} to ${FEED}` : `\nUploaded, but ${FEED}releases.win.json (HTTP ${res.status}) does not list v${version} yet - check the VPS route /updates.`)
process.exit(live ? 0 : 2)
})()