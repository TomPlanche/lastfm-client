# Releasing

This file shows how to publish a new version of `lastfm-client`. The project uses [cargo-release](https://github.com/crate-ci/cargo-release). The settings are in `release.toml`.

## Before you start

1. Install the tool: `cargo install --locked cargo-release`.
2. Log in to crates.io once: `cargo login`.
3. Switch to the `main` branch. Pull the latest commits. The working tree must be clean.
4. Open `CHANGELOG.md`. Make sure that the section `## [Unreleased]` has an entry for each change that users can see.

## Choose the version

Use these rules:

- Change the patch number for a bug fix with no API change.
- Change the minor number for a new feature or for a change that does not break the API.
- Change the major number for a change that breaks the API.

The CI job `semver` runs `cargo semver-checks` on each pull request. It finds API breaks that the version number does not show.

## Test the release

Run the command without `--execute`. The command shows each step and changes nothing:

```bash
cargo release minor
```

Replace `minor` with `patch`, `major`, or an exact version such as `6.3.0`.

## Publish

Run the command with `--execute`:

```bash
cargo release minor --execute
```

The command does these steps in order:

1. It changes the version in `Cargo.toml` and `Cargo.lock`.
2. It moves the entries of `[Unreleased]` into a section with the new version and the date.
3. It makes one commit with the message `chore(release): Bump the version to X.Y.Z`.
4. It publishes the crate to crates.io.
5. It creates the tag `vX.Y.Z`.
6. It pushes the commit and the tag.

If a step fails, the later steps do not run. Publishing to crates.io cannot be undone. You can only yank a version.

## Version already in `Cargo.toml`

A feature branch can already set the new version in `Cargo.toml` and in `CHANGELOG.md`. In this case, the `main` branch has a version that no tag marks. Create the tag and publish by hand:

```bash
cargo publish
git tag -a vX.Y.Z -m "Release X.Y.Z"
git push origin vX.Y.Z
```

Do not use `cargo release` for this case. Bump the version only in the release commit from now on.
