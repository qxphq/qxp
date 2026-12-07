// Parse the canonical qxp logomark SVG into a form the platform emitters
// can consume: viewBox side, raw paths (d + translate), absolute subpath
// ops (for SwiftUI), and a single concatenated path-d (for the web Logo /
// favicon, which want one `d` string).
//
// The canonical SVG (spec/assets/qxp.svg) is a solid monochrome silhouette
// made of two `fill` paths, each starting `m0 0` under a translate(). We
// bake the translate into absolute coordinates so downstream consumers
// need no transform attribute.

import { readFileSync } from "node:fs";

export function parseViewBox(svg) {
  const m = svg.match(/viewBox="([\d.\s-]+)"/);
  if (!m) throw new Error("canonical svg: no viewBox");
  const v = m[1].trim().split(/[\s,]+/).map(Number);
  if (v.length !== 4 || v[2] !== v[3]) {
    throw new Error(`canonical svg: non-square viewBox ${m[1]}`);
  }
  return v[2];
}

export function parsePaths(svg) {
  const out = [];
  for (const m of svg.matchAll(/<path\b([^>]*?)\/?>/gs)) {
    const attrs = m[1];
    const d = attrs.match(/\bd="([^"]+)"/);
    if (!d) continue;
    let tx = 0,
      ty = 0;
    const t = attrs.match(/\btransform="translate\(([^)]+)\)"/);
    if (t) {
      const parts = t[1].trim().split(/[\s,]+/);
      tx = Number(parts[0]);
      ty = parts.length > 1 ? Number(parts[1]) : 0;
    }
    out.push({ d: d[1], tx, ty });
  }
  return out;
}

const NUM_RE = /-?\d*\.?\d+(?:[eE][-+]?\d+)?/y;

function* tokenize(d) {
  let i = 0;
  while (i < d.length) {
    const c = d[i];
    if (/[a-zA-Z]/.test(c)) {
      const cmd = c;
      i += 1;
      const args = [];
      while (i < d.length) {
        if (" ,\t\n".includes(d[i])) {
          i += 1;
          continue;
        }
        NUM_RE.lastIndex = i;
        const mm = NUM_RE.exec(d);
        if (mm && mm.index === i) {
          args.push(Number(mm[0]));
          i = NUM_RE.lastIndex;
        } else break;
      }
      yield [cmd, args];
    } else if (" ,\t\n".includes(c)) {
      i += 1;
    } else {
      throw new Error(`unexpected char ${JSON.stringify(c)} at ${i}`);
    }
  }
}

// Convert a path `d` (with a translate baked in) into absolute subpaths.
// Each subpath is an array of ops: ["M",x,y] | ["L",x,y] |
// ["C",c1x,c1y,c2x,c2y,x,y] | ["Z"]. Only the command set the canonical
// mark actually uses (M/m, L/l/H/h/V/v, C/c, Z/z) is handled.
export function toSubpaths(d, tx = 0, ty = 0) {
  const subs = [];
  let cur = [];
  let cx = 0,
    cy = 0,
    sx = 0,
    sy = 0;
  let pc1x = 0,
    pc1y = 0;
  const flush = () => {
    if (cur.length) subs.push(cur);
    cur = [];
  };
  for (const [cmd, args] of tokenize(d)) {
    const rel = cmd === cmd.toLowerCase();
    const C = cmd.toUpperCase();
    if (C === "M") {
      flush();
      let x = args[0],
        y = args[1];
      if (rel) {
        x += cx;
        y += cy;
      }
      cx = x;
      cy = y;
      sx = cx;
      sy = cy;
      cur = [["M", cx + tx, cy + ty]];
      let i = 2;
      while (i < args.length) {
        x = args[i];
        y = args[i + 1];
        if (rel) {
          x += cx;
          y += cy;
        }
        cx = x;
        cy = y;
        cur.push(["L", cx + tx, cy + ty]);
        i += 2;
      }
    } else if (C === "L") {
      for (let i = 0; i < args.length; i += 2) {
        let x = args[i],
          y = args[i + 1];
        if (rel) {
          x += cx;
          y += cy;
        }
        cx = x;
        cy = y;
        cur.push(["L", cx + tx, cy + ty]);
      }
    } else if (C === "H") {
      for (const a of args) {
        cx = rel ? cx + a : a;
        cur.push(["L", cx + tx, cy + ty]);
      }
    } else if (C === "V") {
      for (const a of args) {
        cy = rel ? cy + a : a;
        cur.push(["L", cx + tx, cy + ty]);
      }
    } else if (C === "C") {
      for (let i = 0; i < args.length; i += 6) {
        let c1x = args[i],
          c1y = args[i + 1],
          c2x = args[i + 2],
          c2y = args[i + 3],
          x = args[i + 4],
          y = args[i + 5];
        if (rel) {
          c1x += cx;
          c1y += cy;
          c2x += cx;
          c2y += cy;
          x += cx;
          y += cy;
        }
        pc1x = c2x;
        pc1y = c2y;
        cx = x;
        cy = y;
        cur.push(["C", c1x + tx, c1y + ty, c2x + tx, c2y + ty, cx + tx, cy + ty]);
      }
    } else if (C === "S") {
      for (let i = 0; i < args.length; i += 4) {
        let c2x = args[i],
          c2y = args[i + 1],
          x = args[i + 2],
          y = args[i + 3];
        if (rel) {
          c2x += cx;
          c2y += cy;
          x += cx;
          y += cy;
        }
        const c1x = 2 * cx - pc1x;
        const c1y = 2 * cy - pc1y;
        pc1x = c2x;
        pc1y = c2y;
        cx = x;
        cy = y;
        cur.push(["C", c1x + tx, c1y + ty, c2x + tx, c2y + ty, cx + tx, cy + ty]);
      }
    } else if (C === "Z") {
      cur.push(["Z"]);
      cx = sx;
      cy = sy;
    } else {
      throw new Error(`unhandled path command ${cmd}`);
    }
  }
  flush();
  return subs;
}

function fmtNum(v) {
  const s = (+v.toFixed(4)).toString();
  return s === "-0" ? "0" : s;
}

// Real ink bounds of the absolute subpaths, in viewBox units, so a consumer
// can frame the mark instead of the viewBox it happens to sit in (the
// canonical one leaves ~9% empty on each side). Curve extrema are exact.
export function inkBounds(subpaths) {
  let minX = Infinity,
    minY = Infinity,
    maxX = -Infinity,
    maxY = -Infinity;
  const growX = (v) => {
    if (v < minX) minX = v;
    if (v > maxX) maxX = v;
  };
  const growY = (v) => {
    if (v < minY) minY = v;
    if (v > maxY) maxY = v;
  };
  // One axis of a cubic: its endpoints plus the roots of B'(t) inside (0,1).
  const extrema = (p0, p1, p2, p3) => {
    const out = [p0, p3];
    const a = 3 * (-p0 + 3 * p1 - 3 * p2 + p3);
    const b = 6 * (p0 - 2 * p1 + p2);
    const c = 3 * (p1 - p0);
    const roots = [];
    if (Math.abs(a) < 1e-12) {
      if (Math.abs(b) > 1e-12) roots.push(-c / b);
    } else {
      const disc = b * b - 4 * a * c;
      if (disc >= 0) {
        const r = Math.sqrt(disc);
        roots.push((-b + r) / (2 * a), (-b - r) / (2 * a));
      }
    }
    for (const t of roots) {
      if (!(t > 0 && t < 1)) continue;
      const u = 1 - t;
      out.push(u * u * u * p0 + 3 * u * u * t * p1 + 3 * u * t * t * p2 + t * t * t * p3);
    }
    return out;
  };
  for (const sub of subpaths) {
    let px = 0,
      py = 0;
    for (const op of sub) {
      if (op[0] === "M" || op[0] === "L") {
        px = op[1];
        py = op[2];
        growX(px);
        growY(py);
      } else if (op[0] === "C") {
        const [, c1x, c1y, c2x, c2y, x, y] = op;
        for (const v of extrema(px, c1x, c2x, x)) growX(v);
        for (const v of extrema(py, c1y, c2y, y)) growY(v);
        px = x;
        py = y;
      }
    }
  }
  return { minX, minY, maxX, maxY, width: maxX - minX, height: maxY - minY };
}

// Re-serialise absolute subpaths to a compact SVG `d` string.
export function subpathsToD(subs) {
  const parts = [];
  for (const sub of subs) {
    for (const op of sub) {
      if (op[0] === "M") parts.push(`M${fmtNum(op[1])} ${fmtNum(op[2])}`);
      else if (op[0] === "L") parts.push(`L${fmtNum(op[1])} ${fmtNum(op[2])}`);
      else if (op[0] === "C")
        parts.push(
          `C${fmtNum(op[1])} ${fmtNum(op[2])} ${fmtNum(op[3])} ${fmtNum(op[4])} ${fmtNum(op[5])} ${fmtNum(op[6])}`,
        );
      else if (op[0] === "Z") parts.push("Z");
    }
  }
  return parts.join("");
}

// Load the canonical mark and return everything the emitters need.
export function loadCanonical(path) {
  const svg = readFileSync(path, "utf8");
  const vb = parseViewBox(svg);
  const rawPaths = parsePaths(svg);
  if (!rawPaths.length) throw new Error("canonical svg: no <path> elements");
  // Both fills are positive (union silhouette) — no winding reversal.
  const subpaths = rawPaths.flatMap((p) => toSubpaths(p.d, p.tx, p.ty));
  const combinedD = subpathsToD(subpaths);
  return { svg, viewBox: vb, rawPaths, subpaths, combinedD };
}
