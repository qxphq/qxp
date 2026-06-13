# qxp assets — canonical icon source

One canonical logomark, one generator, all platform icons. Centralises what
used to be duplicated per-platform pipelines (`desktop/assets`, `ios/assets`).

```
spec/assets/
  qxp.svg            # THE canonical mark — solid monochrome silhouette, no colour/bg
  generated/         # committed canonical derivatives (the bytes platforms copy)
  scripts/
    generate.mjs     # CLI orchestrator
    lib/svg.mjs      # canonical SVG -> viewBox / subpaths / single path-d
    lib/raster.mjs   # sharp: gradient-on-dark-tile rasteriser
    lib/platforms/   # one module per platform (desktop, ios)
```

## The mark

`qxp.svg` is **only the shape** — a solid silhouette (two `fill` subpaths,
no background, no gradient). All colour lives in the generator. Do not add a
background or gradient to the SVG. To change the logo, replace `qxp.svg` and
regenerate.

## Brand recipe (in `lib/raster.mjs`)

A vertical gradient — `#00FF9D` (top) → `#22CCAA` (bottom) — painted through
the silhouette, centred with ~15% margin on an **opaque dark tile**. The tile
is opaque on purpose: a transparent surround makes macOS 26 tint the icon
with its appearance system, and the iOS App Store rejects an alpha channel on
the marketing icon.

## Generate

```
cd spec/assets/scripts && npm install   # first run only (pulls sharp)
node generate.mjs                        # all platforms
node generate.mjs --platform desktop     # desktop only
node generate.mjs --platform ios         # ios only
```

Rasterisation uses **sharp** (libvips + librsvg) — no imagemagick or nix.
Each run rewrites `generated/*` and fans the bytes out to the sibling
checkouts (`../../desktop`, `../../ios`) when present; a missing sibling is
skipped, not an error.

### Desktop (`../../desktop`)
- `frontend/src/lib/qxpLogoPath.ts` — on-screen Logo / QR / favicon path-d
- `frontend/public/icon.svg` — favicon (gradient)
- `src-tauri/icons/icon.png` — 1024 RGBA, gradient on opaque black

`make assets` in the desktop repo runs this then expands `icon.png` into the
full Tauri bundle (`.icns`, `.ico`, sized PNGs) via `tauri icon`.

### iOS (`../../ios`)
- `qxp/Views/LogoShape.swift` — SwiftUI Shape
- `qxp/Assets.xcassets/AppIcon.appiconset/logo.png` — 1024 RGB (no alpha)
- `qxp/Assets.xcassets/Logo.imageset/logo.svg` — vector logo asset

`make icons` in the ios repo runs `generate.mjs --platform ios`. iOS wiring
is the basics for now; sized AppIcon variants land in the dedicated iOS pass.

## Add a platform

Drop a `lib/platforms/<name>.mjs` exporting `generate<Name>({ canonical,
canonicalPath, gen, <name>Root })`, and register it in `PLATFORMS` in
`generate.mjs`. Reuse `composeIcon` for rasters and `emit`/`copyTo` for
fan-out.
