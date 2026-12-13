# myBoard

A minimal keyboard and trackpad made from the devices you already carry. Your phone (or
Surface Duo, or iPad) types and points on your Mac, Windows or Linux computer over your own
local network. It's private: what you type goes only between your two devices, encrypted, and
nothing is kept.

Released under **myAI**.

## Shape

```
style/          The shared look and layouts, as plain files (see docs/STYLE_DSL.md)
  theme.toml      colours, key shape, spacing, type
  boards/*.toml   one file per keyboard layout (rows, key widths, layers)
core/           myboard-core (Rust): everything that isn't drawing or OS input
                  layout engine, touch/mode reducer, wire protocol, pairing,
                  encryption, privacy rules. Pure and tested.
shells/ios/     iPhone, iPad, Surface Duo: a thin SwiftUI app over the core (UniFFI)
hosts/macos/    the computer side: a small tray app that pairs and types/clicks
hosts/windows/    (CGEvent / SendInput / uinput), one per OS, all on the core
hosts/linux/
docs/           DESIGN.md (how it fits together), PRIVACY.md (the guarantees and
                where each is enforced), STYLE_DSL.md (the style and board files)
```

Scope on purpose: keyboard, trackpad, pairing, privacy. Nothing else for now.

## Status

Started 2026-12-12 from the Duo Keys prototype in Unfold Adventures (Swift), which works end
to end on a Surface Duo and a Mac. The style and board files and the design are here; the Rust
core is next (it ports the prototype's pure layout, reducer, protocol and pairing code and its
tests).
