# Publish an update (Velopack, delta-only, self-hosted on the VPS)

## How it works
- Installed copies (installed by `speedfileman-win-Setup.exe`) check `installer.rs::FEED` = `https://api.speed4ca.com/updates/speedfileman/`
  (a static folder served by the tlaunchmt api-server's `/updates` route; VPS dir `/opt/tlaunchmt-api/updates/speedfileman/`).
- The feed holds `releases.win.json` (the manifest) plus per-version `speedfileman-<v>-full.nupkg` and `speedfileman-<v>-delta.nupkg`.
- A client downloads only the delta packages between its version and the newest (full package only if the deltas add up to more:
  `installer::deltas_are_the_smaller_download`). The first release has no delta; every later one does.
- "Important" updates: notes starting with `<!-- rustyfiles: important -->` (published with `--important`) make the app flag the update.
- Dev builds and `scripts/install.ps1` copies are not Velopack-installed and never update.

## Releasing (the checklist)
1. Bump `[workspace.package] version` in `Cargo.toml` (semver; it MUST be higher than the published one, or vpk refuses / clients ignore it).
2. Commit it.
3. Run `node scripts/publish-update.js "short release notes" [--important]`.
   - If a copy of the app is running from `target/release` the build fails with "Access is denied". Either close it or build elsewhere:
     `CARGO_TARGET_DIR=E:/Projects/fileman2-tabs/.tmp/target node scripts/publish-update.js "notes"`.
   - `--skip-build` repacks the existing exes; `--dry-run` packs into `.tmp/Releases` and uploads nothing.
4. Success ends with "Published vX to <feed>" and a delta line ("Delta package: ... MB"). No delta line after the first release = something is wrong
   (the download of the previous package from the feed failed); do not ignore it, or every client downloads the full package.
5. Tag: `git tag vX && git push origin vX` (optional; the GitHub release workflow is no longer the update path).

## What the script does (scripts/publish-update.js)
build -> `vpk download http` of the feed's newest full package (the delta base) -> `vpk pack` -> upload new files as `.part` then rename
-> merge the VPS manifest with the new assets (keep the 10 newest versions) -> upload `releases.win.json` LAST (this makes the release live)
-> delete packages no longer listed -> fetch the live manifest and check it lists the version.

## Setup on a new machine
- `vpk` 1.2.161 (`dotnet tool install -g vpk --version 1.2.161`; same as the velopack crate), `ssh`/`scp`, node.
- `scripts/publish-update.config.json` (gitignored; copy the `.example`): VPS host, user, key path, remoteDir, feedUrl.

## Gotchas
- Never edit/delete files on the VPS by hand while a release is uploading; the manifest is the only thing clients trust.
- Packs are unsigned: SmartScreen may warn on Setup.exe.
- x64 only (the old GitHub workflow also built ARM64; not ported). The beta switch has no effect (stable feed only).
- Published: v0.1.0 on 2026-12-04 (first release, no delta).
