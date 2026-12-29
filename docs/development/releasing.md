# Releasing

1. Set the version in `Cargo.toml`, `app/package.json` and `app/src-tauri/tauri.conf.json`, and rename **Unreleased** in `CHANGELOG.md`. Check with `python3 scripts/check_version.py 0.2.0`.
2. Merge to `main`.
3. Publish a GitHub release with a new tag, such as `v0.2.0`.

The **App release** workflow then builds for Apple silicon, Intel Macs, Windows and Linux, signs, and attaches the installers and `SHA256SUMS`. To repeat it for an existing tag, start the workflow by hand.

Tags cannot be moved or deleted. If a release is wrong, publish the next version.

## Signing

Secrets and variables live in the `apps-release` environment of the repository. Each system has a switch: when it is `true`, a missing secret stops the release; when it is not, the package is built unsigned and the workflow says so.

### macOS

Set the variable `MACOS_SIGNING_ENABLED` to `true` and these secrets, the same ones AgenticOS uses:

| Secret | Value |
|---|---|
| `APPLE_CERTIFICATE` | Developer ID Application certificate with its key, `.p12`, in base64 |
| `APPLE_CERTIFICATE_PASSWORD` | password of the `.p12` |
| `APPLE_SIGNING_IDENTITY` | full name of the certificate |
| `APPLE_TEAM_ID` | team identifier |
| `APPLE_ID` | Apple account used for notarization |
| `APPLE_PASSWORD` | app-specific password of that account |

The app and the disk image are both notarized, so a downloaded file opens without a warning. macOS ties Full Disk Access to the signature, so the access survives updates.

### Windows

Certificates trusted by Windows can no longer be exported to a file, so signing goes through [Azure Artifact Signing](https://learn.microsoft.com/azure/artifact-signing/). It needs an account with a verified organization, a public trust certificate profile, and an app registration allowed to sign with it.

Set `WINDOWS_SIGNING_ENABLED` to `true` and:

| Name | Kind | Value |
|---|---|---|
| `AZURE_TENANT_ID`, `AZURE_CLIENT_ID`, `AZURE_CLIENT_SECRET` | secrets | the app registration |
| `AZURE_SIGNING_ENDPOINT` | variable | endpoint of the account's region |
| `AZURE_SIGNING_ACCOUNT` | variable | name of the signing account |
| `AZURE_SIGNING_PROFILE` | variable | name of the certificate profile |

The workflow signs the program and both installers, then checks each signature. SmartScreen can still warn about a new program until it has been downloaded often enough.

### Linux

Packages are not signed. Use `SHA256SUMS`.
