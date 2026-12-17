# Notes for App Review

What to paste into App Store Connect's *Notes for the reviewer*, and why. Keep this in step
with the app: if a sentence here stops being true, fix the app or the note before submitting.

## Review note (draft)

> myBoard turns an iPhone or iPad into a wireless keyboard and trackpad for the user's own
> computer, over the local network only. There are no accounts or servers.
>
> **Why a keyboard uses the camera.** On an open iPhone Duo, iOS lends an app the outer
> screen only while the app's camera is running with a live preview
> (`CameraCaptureAccessory`). myBoard uses the outer screen as a rear trackpad, so the camera
> runs only while the rear trackpad is on. It also runs while scanning the pairing code shown
> on the computer. Both times it uses the lowest resolution and frame rate, a live preview
> stays on screen, the camera turns off when the mode ends or after five minutes without a
> touch, and no frame is recorded, analysed, stored or sent: the capture session has no
> outputs.
>
> **Where to find it.** Rear touch and rear gestures are **Pro** features, unlocked by an
> in-app purchase. To try them: open the iPhone Duo flat, tap **Back trackpad** in the top
> bar, then turn on *Use the outer screen*. On other devices, the same screen has a practice
> pad on the front that needs no camera.
>
> **Local network.** Used only to find and connect to the user's own computer (Bonjour,
> `_myboard._tcp`). Everything sent is encrypted end to end with a key made at pairing.

## Not built yet (true before submitting)

- The Pro in-app purchase. Until it exists, drop the "Pro" sentence.
- QR-code pairing. Until it exists, drop "scanning the pairing code" here and in the
  `NSCameraUsageDescription` text in `shells/ios/project.yml`.
