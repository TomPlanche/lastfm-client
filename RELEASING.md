# Releasing

This file shows how to publish a new version of `lastfm-client`. The project uses [cargo-release](https://github.com/crate-ci/cargo-release) on your machine and a CI workflow that publishes to crates.io. The settings of `cargo-release` are in `release.toml`. The workflow is in `.forgejo/workflows/release.yml`.

## One-time setup

1. Install the tool: `cargo install --locked cargo-release`.
2. Create a token on crates.io with the scope `publish-update`.
3. In the Forgejo repository, open Settings, then Actions, then Secrets. Add the secret `CARGO_REGISTRY_TOKEN` with the token.

## Before each release

1. Switch to the `main` branch. Pull the latest commits. The working tree must be clean.
2. Open `CHANGELOG.md`. Make sure that the section `## [Unreleased]` has an entry for each change that users can see.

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

## Start the release

Run the command with `--execute`:

```bash
cargo release minor --execute
```

The command does these steps in order:

1. It changes the version in `Cargo.toml` and `Cargo.lock`.
2. It moves the entries of `[Unreleased]` into a section with the new version and the date.
3. It makes one commit with the message `chore(release): Bump the version to X.Y.Z`.
4. It creates the tag `vX.Y.Z`.
5. It pushes the commit and the tag.

The command does not publish. The push of the tag starts the workflow `Release`. The workflow does these checks, then publishes:

1. The tagged commit is on the `main` branch.
2. The tag matches the version in `Cargo.toml`.
3. `CHANGELOG.md` has a section for the version.
4. `cargo publish --locked` publishes the crate to crates.io.

If a check fails, the workflow does not publish. Publishing to crates.io cannot be undone. You can only yank a version.

## Version already in `Cargo.toml`

A feature branch can already set the new version in `Cargo.toml` and in `CHANGELOG.md`. In this case, the `main` branch has a version that no tag marks. Do not use `cargo release`. Push the tag by hand. The workflow publishes the crate:

```bash
git tag -a vX.Y.Z -m "Release X.Y.Z"
git push origin vX.Y.Z
```

Bump the version only in the release commit from now on.
