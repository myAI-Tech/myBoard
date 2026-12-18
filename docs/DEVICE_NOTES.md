# Device notes

What the Duo Keys prototype learned on real hardware (the Duo, iPhones, an iPad and a Mac, on
iOS 27.1 and macOS), so myBoard doesn't have to learn it again. Sources: the prototype's code (now in
`prototype/swift/`), its commit history in Unfold Adventures up to `8cd1ab2`, and Unfold
Adventures' `Docs/DEVICE_FACTS.md`. **Unconfirmed** marks anything not yet measured.

## Screens and the hinge

- **The hinge is a reserved region of kind `.division`.** Read it with
  `GeometryReader`'s `proxy.reservedRegions(kind: .division, options: .includeInactive,
  layoutDirectionBehavior: .fixed)`. Its frame is the dead zone between the panels: when it runs
  top to bottom, the Duo is open flat with a panel each side. This is the `hinge` rectangle
  myBoard's layout takes (`Screen::hinge`).
- **Open or closed comes from the hinge, not the screen.** SwiftUI's `onHingeChange` gives a
  `DeviceHinge` whose `status` is `.closed`, `.partiallyOpen` or `.fullyOpen`. A hinge that
  reports `.closed`, with no division, means we're on the outer screen. That's the
  `duo-closed` posture. An iPad is always `pad`; no hinge at all is a plain phone.
- **The closed Duo's outer screen size is a guess:** 780 x 360 pt, or 700 x 420 pt sideways
  (**unconfirmed**). The prototype's layout was tested at both, and myBoard's snapshots use
  780 x 360.
- **Density is about 6 points per mm** on the Duo before calibration (iPhone Air: 6.04, iPad
  A16: 5.2). The 19 mm key cap depends on it, so it should come from a calibration setting
  rather than be assumed.
- **The Simulator never reports a division region**, so the prototype faked a hinge down
  the middle with `-duoKeysFakeHinge YES`, and a 40 pt camera hole in a corner with
  `-duoKeysFakeCutout br`. Multi-finger
  gestures and the feel of the pointer need the device.

## The camera cutout and safe areas

- **The camera is a reserved region of kind `.occlusion`.** Ask for it with the same call as
  the hinge, with `.includeInactive` so it's reported even when the camera is off. Pass these
  frames to myBoard's layout as the reserved rectangles.
- **Keys avoid only the real cutout, not the whole safe area.** An early build made the keys
  avoid the safe area's side strips too. In landscape that pushed the whole board in by the
  inset and left a wide empty band down one side (fixed in `8cd1ab2`). The safe area's side
  strips only matter for the top bar's buttons and the rounded corners.
- **Draw under the safe area, then place things by hand.** The prototype's screen ignores the
  safe area and reads the window's `safeAreaInsets` itself:
  - Upright, the top inset is the Dynamic Island, so the layout starts below it.
  - The top bar keeps out of both side strips and the cutout, shrinking its labels to icons when
    space is tight.
  - The keys keep out of the cutout only.
- **Where the closed Duo's camera sits** (a bottom corner of the outer screen) and its size are
  **unconfirmed**: `style/boards/duo-closed.toml` reserves a guessed 36 x 36 pt box in the
  bottom-right corner. Measure it from the `.occlusion` region on the device.

## Orientation

On a plain iPhone the prototype locks the screen while the keyboard is open: sideways, or
upright for one-handed. It does this with an app delegate that answers
`supportedInterfaceOrientationsFor` from a static mask, then `requestGeometryUpdate` and
`setNeedsUpdateOfSupportedInterfaceOrientations` on every presented controller so the window
turns at once. The Info.plist still has to list all four orientations; the lock narrows them
at run time.

## The Mac: signing and the Accessibility permission (TCC)

- **Posting key and mouse events needs Accessibility, and only that.** Call
  `CGPreflightPostEventAccess()` and `CGRequestPostEventAccess()`; the app is then listed under
  Privacy & Security › Accessibility. It never reads input, so it needs no Input Monitoring.
  macOS has no Info.plist usage string for this permission, so the app's own menu explains it
  and links to the settings pane.
- **Sign with a real development team, never "Sign to Run Locally".** macOS (TCC) ties the
  Accessibility grant to the code signature. An ad-hoc signature changes on every build, which
  silently cancels the grant: the app looks allowed in Settings but nothing types. The
  prototype signs with `DEVELOPMENT_TEAM` + `Apple Development` for this reason.
- **Check the permission on every event, not once at launch.** The first build checked only at
  start-up, so granting access while it ran changed nothing until a restart. The menu now shows
  *Can type: yes/no* and has a *Test: type "duo"* button.
- **Hardened runtime on, two channels from one code path:** a sandboxed Mac App Store build
  (`network.server` + `network.client`) and an unsandboxed notarized download, picked with the
  `DUOKEYS_CHANNEL` build setting. Sandboxed apps that post input to other apps risk App Review
  guideline 2.4.5; the direct download is the fallback (see `docs/BRIDGE.md`).

## Local network

- **iOS needs two Info.plist keys:** `NSLocalNetworkUsageDescription` (the prompt the first time
  the phone looks for the Mac) and `NSBonjourServices` listing the service type (`_dukeys._tcp`
  in the prototype; myBoard will pick its own). Without the service in the list, browsing finds
  nothing and nothing says why. If the user declines, the prototype shows a "Local network is
  off" screen pointing at Settings.
- **Home networks hand out public IPv6 addresses**, and Bonjour may connect over them. A strict
  "private addresses only" rule then refuses your own Mac. The rule that works: private IPv4,
  loopback, link-local, IPv6 ULA, and a public IPv6 address only when it's on the same /64 as
  one of this device's own addresses.
- **Bonjour can find the Mac but still fail to connect** on some networks. The prototype added a
  *Connect by address* fallback (the Mac's menu shows its address), with the same local-only
  check before dialling. It also said "Found <Mac>: tap here to pair" as soon as it found one,
  instead of "Looking for your Mac..." forever.
- **Let the "wrong code" reply arrive before hanging up**, or the phone just sees the
  connection drop and can't tell the user why.

## Pointer feel

- Feed every coalesced touch sample to the reducer, and send motion after each touch batch.
  Once per display frame felt laggy.
- Don't redraw the screen on finger moves: the prototype's view observes only the mode, held
  keys and layers, which made the pointer noticeably smoother.
- A smooth speed-based acceleration curve (`input::pointer_move` in the core), with Pointer
  speed and Acceleration as settings, felt right; a stepped curve didn't.

## The camera corner on the closed Duo

`duo-closed.toml` sets `camera_button = true`: the camera cutout's corner is dead glass for
keys, so the app's menu (Arrange, Pause, Back trackpad, Computers) sits in a glass ring round
it, and the keys keep 2 mm of glass clear round the ring. The ring is centred on the
`.occlusion` region iOS reports, or on the board's guessed `camera` box until that's measured
on the device.

The pointing stick (`Stick`) is off by default: there wasn't room to roll a finger in the
corner. Turn it on in Arrange and drag it wherever there's glass.
