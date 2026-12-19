# Releases

## Branches

Light gitflow (decided 2026-12-19):
- `master` holds released versions only: each release is a merge from `develop`, followed
  by the version bump and its tag on `master`.
- `develop` is where finished work comes together. New work starts from it.
- `feature/<name>` branches hold one piece of work each, start from `develop` and merge
  back into it when done.
- A fix that can't wait for the next release is a `hotfix/<name>` branch from `master`,
  released from `master` and merged into `develop` too. There are no release branches.
- Releasing: merge `develop` into `master`, run `scripts/bump-version.sh` there, push
  `master` and the tag, then merge `master` back into `develop` so it has the bump.

## Versions and builds

- Versions are semver tags `vX.Y.Z`; `scripts/bump-version.sh` sets `Cargo.toml` and
  makes the tag. Releases are GitHub **pre-releases** while the version is 0.x.
- Pushing a tag runs the Release workflow (`.github/workflows/release.yml`, decided
  2026-11-20): each platform builds on its own GitHub machine with `scripts/release.sh`,
  and one job publishes the pre-release with every archive and a combined
  `SHA256SUMS.txt`. The tag must match `Cargo.toml`'s version or the build fails.
  - macOS: a universal `FarSub.app` (Apple Silicon and Intel), ad-hoc signed.
  - Windows: `farsub.exe` for x86_64.
  - Linux: `farsub` for x86_64 in a `.tar.gz`, built on Ubuntu 22.04 so it runs on
    distributions with that glibc or newer.
- The release notes start as GitHub's generated list of changes and are edited by hand.
- Running the workflow by hand only builds (the archives stay as the run's artifacts);
  `scripts/release.sh` still builds locally for any platform the machine can.
