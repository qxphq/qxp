# qxp assets

The logo and the script that makes the web app's icons from it.

```text
assets/
  qxp.svg            the canonical mark: a solid silhouette, no colour
  scripts/
    generate.mjs     writes web/icon.svg and web/icons/*.png
    lib/svg.mjs      reads the mark's viewBox and paths
    lib/raster.mjs   rasterises with sharp: gradient on a dark tile
```

`qxp.svg` is only the shape. Colour lives in `lib/raster.mjs`: a vertical
gradient (`#00FF9D` to `#22CCAA`) painted through the silhouette, centred
with a margin on an opaque dark tile. The manifest's 192 and 512 icons
round the tile's corners (22%), as desktops show them as they are; iOS and
Android round the others themselves. Do not add colour to the SVG; to
change the logo, replace it and regenerate.

```sh
cd assets/scripts && npm install   # first run only (sharp)
node generate.mjs
```

The generated files are committed.
