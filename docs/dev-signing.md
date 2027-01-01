# Signing the app you build yourself

Outrein keeps its secrets in the macOS Keychain, one item each: a server's key, an app you signed in to, a plugin's setting, this Mac's key for phones. macOS remembers **Always Allow** on an item by who signed the app that asked.

- **Releases** are signed with a Developer ID certificate, which stays the same from version to version. macOS doesn't ask about items a release saved, also after an update.
- **A build from source** has no certificate, so each build is a new app to macOS. It asks again after every change to the Rust code, once for each item Outrein reads.

So on a Mac with an Apple certificate, `npm run tauri dev` and `cargo run` sign the app before they start it. [`.cargo/config.toml`](../.cargo/config.toml) sends every start through [`scripts/run-signed.sh`](../scripts/run-signed.sh), which:

1. takes your **Developer ID Application** certificate, or else your **Apple Development** one;
2. signs the app as a release is signed, with the hardened runtime and the same entitlements, so no other program can load itself into the app and read the keys;
3. starts the app, also when signing didn't work. It says why in the terminal.

Tests and CI are left alone.

## The first time

macOS asks once more for each item, since the signature is new to it. It may also ask whether `codesign` can use your certificate. Choose **Always Allow** each time, and later builds start without questions. Nothing in the Keychain moves or changes, so saved keys and paired phones keep working.

## Without a certificate

A free Apple Account is enough for an Apple Development certificate: in Xcode, **Settings › Accounts › Manage Certificates › + › Apple Development**. A certificate you made yourself doesn't help, because macOS ties the permission to an Apple developer team.

## Settings

| `OUTREIN_DEV_SIGN` | |
| --- | --- |
| `off` | Don't sign. A debugger such as `lldb` can't attach to a signed app. It also needs [debugger data](build-space.md#using-a-debugger). |
| a certificate's name or hash | Use this one, from `security find-identity -v -p codesigning`. |

The program at `src-tauri/target/debug/outrein` is signed only when Cargo starts it. If you run a fresh build by its path, macOS asks as before.
