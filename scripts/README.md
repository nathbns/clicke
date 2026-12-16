# Scripts

## The Rust app (`bundle.sh`)

`bundle.sh` builds the Rust app (`crates/clicke`) and makes a signed app bundle in `build/bundle/`:
the binary, `Info.plist` (the Swift app's, without Sparkle), English and French `InfoPlist.strings`,
the icon and the guide's films.

```sh
scripts/bundle.sh                 # "Clické Dev.app" (nat.clicke-.dev), release build
scripts/bundle.sh --debug         # quicker to build
scripts/bundle.sh --official      # "Clické.app" (nat.clicke-): the installed app's settings and history
```

The dev app has its own preferences, history and Screen Recording permission, so it runs next to
the installed Clické (quit Clické first: both use the same shortcuts). It is signed with
`CLICKE_SIGN_IDENTITY`, else `DEVELOPER_ID_APPLICATION`, else the first Apple Development identity
in the keychain; a stable identity keeps the Screen Recording permission from one build to the next.

### Public builds

`--official` signs with the self-signed **"Clické"** identity (in the login keychain) by default
and refuses to build without it. It's free and isn't notarized, so on first launch macOS says it
can't check the app: users open it once from System Settings › Privacy & Security › Open Anyway.
Its signature stays the same from one release to the next, so users keep the Screen Recording
permission when they update, and it names no one (an Apple Development certificate carries its
owner's email).

Keep the certificate: a new one changes the signature, and every user would have to grant Screen
Recording again. Its backup (`.p12` and password) is outside the repository, never in it. To set it
up on another Mac:

```sh
security import clicke-signing.p12 -k ~/Library/Keychains/login.keychain-db -P "$PASSWORD" -T /usr/bin/codesign
security find-identity -p codesigning   # "Clické" (CSSMERR_TP_NOT_TRUSTED) is expected
```
