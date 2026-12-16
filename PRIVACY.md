# Privacy

**Your screenshots never leave your Mac.** Clické captures, edits, reads and redacts your screenshots on your Mac. It has no analytics, no telemetry, no crash reporting, no ads and no account.

This page lists everything Clické does with your data, every network connection it can make, and how to remove what it stores.

## What happens on your Mac

- **Capturing.** macOS's `screencapture` takes the screenshot for Clické. The image goes to a temporary file in your user's temporary folder, which only you can read. Clické deletes that file as soon as it has read the image, and it empties the folder again when it quits.
- **Editing and exporting.** Backgrounds, frames, shadows, redaction and exports are computed on your Mac. Copy puts the image on your clipboard. Save writes it where you choose. Drag and drop gives the receiving app a temporary file, which Clické deletes after an hour or when it quits.
- **Text recognition and detection.** Reading text (OCR), finding sensitive text to redact, detecting faces, QR codes, links, dates and addresses all use Apple's on-device frameworks (Vision, Data Detection). The recognized text stays in memory. Clické never sends it anywhere, and writes it out only when you copy or save it, or hand it to Calendar or Contacts (below).
- **Scanned codes.** For a QR code that holds an event or a contact, **Add to Calendar** and **Add to Contacts** write it to a temporary file in your user's temporary folder and open that file in Calendar or Contacts, which ask you before importing anything. Clické removes these files automatically.
- **Selecting text.** **Select Text** in the editor uses macOS Live Text. Its menus are macOS's own: if you choose a service there, such as Look Up, Translate or a web search, macOS hands the selected text to that service. Detected links, phone numbers and addresses open in the app macOS chooses for them.
- **Backgrounds.** The generated backgrounds are drawn by Clické on your Mac. The **Desktop Wallpaper** background reads your current desktop picture where it is, when you pick it. Clické never copies it. If the picture is in a folder macOS protects (Desktop, Documents, Downloads, iCloud Drive, an external disk), macOS asks you first. Wallpapers may be protected by copyright, so check before you publish a screenshot that uses one.

## Network connections

Clické makes **only** the connections below. Apart from Claude, which you choose yourself, none of them includes your screenshots, the text in them or your clipboard.

| Connection | When | What is sent | To |
|---|---|---|---|
| **Update check** | Only after you allow automatic checks (Clické asks once, on its second launch), or when you choose **Check for Updates…** | A request for the latest release. Like any web request, it reveals your IP address. Nothing about you or your Mac is sent. | GitHub (`api.github.com`, the releases of `nathbns/clicke`) |
| **Update page** | When an update is available and you choose to see it | Clické opens the release page in your web browser. Nothing installs by itself | GitHub |
| **Ollama** (Templates) | When the Templates gallery opens (to list its models), and when you pick Ollama there | Your screenshot, to write the template's words. It stays on your Mac (`localhost`) | Ollama, if it runs on your Mac |
| **Claude** (Templates) | Only if you choose Claude in the Templates gallery, which needs your own Anthropic API key in the Keychain | The screenshot and its text, to write the template's words | Anthropic (`api.anthropic.com`) |

Apple Intelligence, the other engine for Templates, runs on your Mac.

Links you open from Clické (a link in a QR code, this page) open in your web browser, not in Clické. **Show in Maps** opens Apple Maps on the place a QR code points to, so Apple receives its coordinates.


## Permissions

- **Screen Recording**: required to capture the screen. Clické asks for it the first time you take a screenshot.
- **Files in protected folders**: only if you pick the Desktop Wallpaper background and your wallpaper is stored in such a folder.
- **Login item**: only if you turn on "Launch at login".

You can turn these off at any time in System Settings > Privacy & Security, and System Settings > General > Login Items.

## What Clické stores

| Data | Where |
|---|---|
| Settings (shortcuts, sounds, after-capture actions, save folder), window positions | Clické's preferences file in `~/Library/Preferences/` |
| History: your recent captures, their thumbnails and the text recognized in them, to search it | `~/Library/Application Support/nat.clicke-/History.noindex` (Spotlight doesn't index it). Kept a month by default; Settings can keep it shorter or longer, turn text search off or turn the history off |
| Temporary capture and drag files, and the event or contact files handed to Calendar or Contacts | Your user's temporary folder. Removed automatically |
| Screenshots you save | Where you choose |

## Removing your data

1. Quit Clické, then move it to the Trash.
2. Delete its preferences and history. In Terminal:

   ```sh
   defaults delete nat.clicke-
   rm -rf ~/Library/Application\ Support/nat.clicke-
   ```

3. Remove the permissions: System Settings > Privacy & Security > Screen & System Audio Recording, select Clické and click –.

## Questions

Open an issue on [GitHub](https://github.com/nathbns/clicke/issues). If this page changes, the change is visible in this repository's history.
