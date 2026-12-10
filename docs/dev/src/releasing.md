# Releasing

1. Update `CHANGELOG.md` (Keep a Changelog) and write
   `docs/release-notes/<version>.md` and `.ja.md`.
2. Bump `version` in the workspace `Cargo.toml` (semantic versioning: a new save
   format or protocol version is at least a minor bump) and `nix/bin.nix`.
3. Run the full CI locally or wait for it on the branch.
4. Tag `v<version>` and push the tag. `release.yml` builds the bundles
   (Linux tar.gz and AppImage, Windows zip and MSI, macOS tar.gz), the CycloneDX
   SBOM and `SHA256SUMS`, attests build provenance, signs where keys are
   configured, and publishes the GitHub release with the notes.

Builds are reproducible: the toolchain and dependencies are pinned
(`rust-toolchain.toml`, `Cargo.lock`, `--locked`), `SOURCE_DATE_EPOCH` is set
from the tag's commit and paths are remapped, so the same commit builds the
same binary.

Signing hooks (`packaging/sign.sh`) use whatever is configured and skip with a
notice otherwise: `MINISIGN_SECRET_KEY` for a minisign signature of the
checksums, `WINDOWS_SIGN_PFX`/`WINDOWS_SIGN_PASSWORD` for Authenticode on the
Windows files, `APPLE_SIGN_IDENTITY` for macOS.
