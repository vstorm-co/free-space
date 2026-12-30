# Releasing

1. Set the version in `Cargo.toml`, `app/package.json` and `app/src-tauri/tauri.conf.json`, and rename **Unreleased** in `CHANGELOG.md` to that version. Check with `python3 scripts/release.py`.
2. Merge to `main`.
3. Start the **App release** workflow on `main` with **publish** turned on:

```bash
gh workflow run app-release.yml --ref main -f publish=true
```

The workflow builds for Apple silicon, Intel Macs, Windows and Linux, signs, installs each package and starts the program. Only when everything passed does it create the tag and the release, with the installers, `SHA256SUMS`, a proof of origin and the text from the changelog. A failed run leaves nothing behind, so fix the problem and start it again.

Without **publish** it is a rehearsal: the installers are attached to the run. On another branch than `main` they are not signed, because the secrets are not available there.

Tags cannot be moved or deleted. If a release is wrong, publish the next version.

## Signing

Secrets and variables live in the `apps-release` environment of the repository, which only `main` can use. Each system has a switch: when it is `true`, a missing secret stops the release; when it is not, the package is built unsigned and the workflow says so. A release without Apple signing is refused, because macOS would not open the app.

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

GitHub never shows a saved secret again, so they cannot be copied from the AgenticOS repository. Each command asks for the value, which keeps it out of the shell history:

```bash
gh secret set APPLE_CERTIFICATE_PASSWORD --env apps-release
```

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

Packages are not signed. Use `SHA256SUMS` or the proof of origin.
