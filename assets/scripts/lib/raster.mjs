// Rasterise the canonical mark into a gradient-on-dark icon using sharp
// (libvips + librsvg). Mirrors the brand recipe the platforms used before
// centralisation: a vertical gradient (#00FF9D top -> #22CCAA bottom)
// painted through the logo silhouette, centred with margin on an opaque
// dark tile. The opaque tile (no transparent surround) matches qxp-ios and
// stops macOS 26 from tinting a see-through icon.

import sharp from "sharp";

export const BRAND = {
  gradTop: "#00FF9D",
  gradBottom: "#22CCAA",
  background: "#000000",
  fill: 0.7, // logo occupies ~70% of the tile, ~15% margin each side
};

// Render the canonical SVG and return its alpha channel as a 1-channel
// silhouette mask (white = logo), at `res` px square.
async function silhouette(svg, res) {
  return sharp(Buffer.from(svg))
    .resize(res, res, { fit: "contain", background: { r: 0, g: 0, b: 0, alpha: 0 } })
    .ensureAlpha()
    .extractChannel(3)
    .toColourspace("b-w")
    .png()
    .toBuffer();
}

function gradientSvg(size, y1, y2, top, bottom) {
  return `<svg xmlns="http://www.w3.org/2000/svg" width="${size}" height="${size}">
  <defs>
    <linearGradient id="g" gradientUnits="userSpaceOnUse" x1="0" y1="${y1}" x2="0" y2="${y2}">
      <stop offset="0%" stop-color="${top}"/>
      <stop offset="100%" stop-color="${bottom}"/>
    </linearGradient>
  </defs>
  <rect width="${size}" height="${size}" fill="url(#g)"/>
</svg>`;
}

// Produce a `size`x`size` icon PNG buffer. `alpha:true` keeps an (opaque)
// RGBA channel — Tauri's generate_context validates RGBA; icons need it.
// `alpha:false` flattens to RGB — the iOS App Store rejects an alpha
// channel on the marketing icon. `radius` (a fraction of `size`) rounds
// the tile's corners, transparent outside, for platforms that show the
// icon as it is (desktop Linux, Windows).
export async function composeIcon(svg, size, opts = {}) {
  const { gradTop, gradBottom, background, fill } = { ...BRAND, ...opts };
  const alpha = opts.alpha !== false;

  // Silhouette at 2x headroom, then trim to the logo's real bbox.
  const mask2x = await silhouette(svg, size * 2);
  const trimmed = await sharp(mask2x).trim().toBuffer();
  const tMeta = await sharp(trimmed).metadata();

  // Scale to FILL of the tile, preserving aspect; centre on a black tile.
  const fillpx = Math.round(size * fill);
  const scale = fillpx / Math.max(tMeta.width, tMeta.height);
  const sw = Math.round(tMeta.width * scale);
  const sh = Math.round(tMeta.height * scale);
  const top = Math.round((size - sh) / 2);
  const left = Math.round((size - sw) / 2);

  const maskN = await sharp(trimmed)
    .resize(sw, sh, { fit: "fill" })
    .extend({
      top,
      bottom: size - sh - top,
      left,
      right: size - sw - left,
      background: { r: 0, g: 0, b: 0, alpha: 255 },
    })
    .toColourspace("b-w")
    .extractChannel(0)
    .raw()
    .toBuffer();

  // Gradient spans the logo's vertical band; pad keeps solid colour above
  // /below so any antialiased fringe still lands on-brand.
  const grad = await sharp(Buffer.from(gradientSvg(size, top, top + sh, gradTop, gradBottom)))
    .removeAlpha()
    .raw()
    .toBuffer();

  // Paint the gradient through the mask: gradient RGB + mask as alpha.
  // Round-trip through PNG so sharp tags the 4th channel as real alpha
  // (a raw joinChannel leaves it an untagged 4th band that composite/
  // flatten ignore).
  const maskedGrad = await sharp(grad, { raw: { width: size, height: size, channels: 3 } })
    .joinChannel(maskN, { raw: { width: size, height: size, channels: 1 } })
    .png()
    .toBuffer();

  // Composite the masked gradient over an opaque dark tile. The result is
  // fully opaque: gradient inside the silhouette, dark everywhere else.
  let out = sharp({
    create: { width: size, height: size, channels: 4, background },
  }).composite([{ input: maskedGrad }]);

  // Compositing over the opaque tile already makes every pixel opaque;
  // drop the channel entirely when RGB is required (iOS App Store).
  if (!alpha) out = out.flatten({ background }).removeAlpha();
  if (alpha && opts.radius) {
    const r = Math.round(size * opts.radius);
    const corners = `<svg xmlns="http://www.w3.org/2000/svg" width="${size}" height="${size}"><rect width="${size}" height="${size}" rx="${r}" fill="#fff"/></svg>`;
    out = sharp(await out.png().toBuffer()).composite([{ input: Buffer.from(corners), blend: "dest-in" }]);
  }
  return out.png().toBuffer();
}
