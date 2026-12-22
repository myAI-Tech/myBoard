# Features

What myBoard does today, what's being built, and what's planned, by tier. Written to go on
the project's pages as it is.

There are two tiers:

- **Free**: the whole keyboard and trackpad, on every device and computer, for good. Nothing
  that makes it a good keyboard is held back.
- **Pro**: a one-time unlock (no subscription) for power features: more ways to arrange and
  switch, and more ways to make the keys do things. While myBoard is in testing, every Pro
  feature is free to try.

Both tiers make the same privacy promise: what you type goes only between your device and
your computer, over your own network or Bluetooth, encrypted. No servers, no accounts, no analytics, and
nothing you type is logged. Every one of those guarantees is backed by a test
([PRIVACY.md](PRIVACY.md), [HOW_IT_STAYS_PRIVATE.md](HOW_IT_STAYS_PRIVATE.md)).

Status: **Ready** works now in the test builds. **Testing** is built and being tried on
devices. **Planned** isn't built yet.

## Free

| feature | what it does | status |
|---|---|---|
| Keyboard | a full keyboard with Shift, Fn, symbol and number layers, key repeat, caps lock | Ready |
| Trackpad | move, click, scroll, drag; hold the space bar (or any row key) and the keys become a trackpad | Ready |
| Pairing | scan a QR code or type a 6-digit code once; after that it connects by itself | Ready |
| Encryption | every connection sealed end to end (SPAKE2 pairing, then Noise), local network only (Bluetooth mode uses Bluetooth's own encryption) | Ready |
| Several computers | pair as many as you like and switch between them from the island or the menu | Ready |
| Layouts for each device | iPhone, iPad and the Surface Duo (open, closed, thumbs), upright and sideways, each with its own board | Ready |
| Arrange | move, size, split or join the board; edge handles to stretch it, pinch for a quick size | Ready |
| Styles | Bridge, Split, One hand (a sweep round your thumb), Full screen and Hex (hexagon keys in a honeycomb) | Ready (Hex: Testing) |
| Thumb arc | each half bent round its thumb, with a curve slider | Ready |
| Resize handles | hold G+H and pull to split or join, hold 1+0 and drag to move; on the one-hand sweep a single grip | Ready |
| Extra rows | Touch Bar (esc, F1 to F12), media keys (brightness, volume, music, apps), screenshot and system keys, gesture keys, each a toggle | Ready |
| Hold keys | Sym held opens emoji; each hold key has a coloured corner, and a legend lists them all | Ready |
| Pointing stick | a ring round the camera (or where you put it) that steers the pointer | Ready |
| Island | on the closed Duo, a pill round the camera showing the connection, opening into the controls | Ready |
| Control centre | tabbed controls: Controls, Arrange, Screens, Pro | Ready |
| Bluetooth keyboard | a backup for when there's no Wi-Fi: an ordinary Bluetooth keyboard and mouse for any computer, with nothing to install | Testing |
| Mac host | a menu-bar app that types and points for your phone | Ready |
| Windows and Linux hosts | the same host for Windows (SendInput) and Linux (libei) | Planned |

## Pro

| feature | what it does | status |
|---|---|---|
| Turn to switch computers | each way of holding the device picks its own computer: sideways for the Mac, upright for the PC, the closed Duo for the iPad | Testing |
| Quick styles | hold Q to switch to the next of your chosen styles (say the sweep, Hex and the plain board) | Testing |
| Bubbles | up to three floating discs: Fingers (swipe as 3 or 4 fingers, scroll as 2, drag as 1; slide on it to change the count) and modifier bubbles (hold or lock Shift, Ctrl+Alt, Cmd) | Testing |
| Your own hold keys | choose what holding a key does (W searches and O takes a screenshot to start with), colour-coded | Testing (choosing your own: Planned) |
| Back trackpad | the open Duo's outer screen as a trackpad from behind, with spread gestures for layers | Testing |
| Swipe typing | slide across the letters to type a word, matched on the device against a built-in word list (nothing is sent anywhere or learned); always on in Hex, a toggle for every other style | Testing |
| Hex clusters | media, function and gesture keys as honeycomb clusters in the Hex style | Testing |
| Free-form pieces | put rows, trackpads and clusters anywhere on the glass and size them, like the home screen | Planned |
| Chords | your own key combinations, one tap or one hold each | Planned |
| Style per position | a keyboard style for each way you hold the device, alongside its computer | Planned |

## Not planned

Things myBoard won't do, because they'd break the privacy promise: cloud sync, accounts,
usage analytics, crash reports that include anything typed, and any server in the middle.
