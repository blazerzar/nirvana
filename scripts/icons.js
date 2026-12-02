#!/usr/bin/env node
//MISE description="Generate the app icons (macOS .icns, Windows .ico) and the in-app logo and favicon"
import { execFileSync } from "node:child_process";
import fs from "node:fs";
import path from "node:path";
import { parseArgs } from "node:util";

const ROOT = path.resolve(import.meta.dirname, "..");
const BUILD = path.join(ROOT, "target", "icons");
const PACKAGING = path.join(ROOT, "packaging", "icons");
const ASSETS = path.join(ROOT, "crates", "nirvana", "assets");

const BRAND = "#FFCB50";
const THEMES = {
  light: { tile: "#FFF8EE", outline: true },
  dark: { tile: "#181715", outline: false },
};
const { theme } = parseArgs({
  options: { theme: { type: "string", default: "dark" } },
}).values;
if (!THEMES[theme]) {
  throw new Error(
    `unknown theme ${theme}, expected ${Object.keys(THEMES).join(" or ")}`,
  );
}
const { tile: TILE, outline: OUTLINE } = THEMES[theme];

const CANVAS = 1024;
// Share of the tile the mark takes, by icon size in px.
const MARK_SCALE = [
  [32, 0.92],
  [64, 0.86],
  [Infinity, 0.83],
];
const WINDOWS = {
  tile: 944,
  outline: { width: 8, opacity: 0.12 },
  sizes: [16, 24, 32, 48, 64, 256],
};
const MACOS_ICON = "nirvana";

// Share of the face radius the in-app logo keeps, for more room between the face and the rays.
const LOGO_FACE = 0.9;
const HANDS = { hour: 305, minute: 60 };
const CROWN = {
  stemW: 11.75,
  stemH: 6,
  capW: 24,
  capH: 8.75,
  btnStemW: 8.5,
  btnStemH: 4,
  btnW: 13.75,
  btnH: 7.75,
};
const TIERS = {
  xs: {
    R: 46.75,
    rw: 18.75,
    ri: 63,
    ro: 86,
    cw: 11.5,
    stemW: 13,
    stemH: 7,
    capW: 33,
    capH: 14,
    btnStemW: 10,
    btnStemH: 5,
    btnW: 20,
    btnH: 13,
  },
  sm: {
    R: 45,
    rw: 15.75,
    ri: 61,
    ro: 84,
    cw: 9.75,
    stemW: 11,
    stemH: 8,
    capW: 30,
    capH: 12,
    btnStemW: 8,
    btnStemH: 6,
    btnW: 18,
    btnH: 11,
  },
  lg: {
    R: 42,
    rw: 11.25,
    ri: 57,
    ro: 80,
    cw: 8,
    stemW: 7,
    stemH: 9,
    capW: 23,
    capH: 8,
    btnStemW: 5,
    btnStemH: 7,
    btnW: 13,
    btnH: 7,
  },
};

const n = (value) => +value.toFixed(2);
const rad = (deg) => (deg * Math.PI) / 180;

function geometry(markPx) {
  const tier = markPx <= 20 ? "xs" : markPx <= 32 ? "sm" : "lg";
  const g = { ...TIERS[tier], tier };
  for (const key of Object.keys(CROWN)) {
    g[key] =
      tier === "lg"
        ? CROWN[key]
        : (TIERS[tier][key] * CROWN[key]) / TIERS.lg[key];
  }
  return g;
}

function capsule(x1, y1, x2, y2, width, fill) {
  const length = Math.hypot(x2 - x1, y2 - y1);
  const angle = (Math.atan2(y2 - y1, x2 - x1) * 180) / Math.PI;
  return `<rect x="${n(-width / 2)}" y="${n(-width / 2)}" width="${n(length + width)}" height="${n(width)}" rx="${n(width / 2)}" fill="${fill}" transform="translate(${n(x1)} ${n(y1)}) rotate(${n(angle)})"/>`;
}

function crownPart(top, stemW, stemH, capW, capH, fill) {
  return (
    `<rect x="${n(-stemW / 2)}" y="${n(-(top + stemH + capH / 2))}" width="${n(stemW)}" height="${n(stemH + capH / 2 + 3)}" rx="${n(stemW * 0.3)}" fill="${fill}"/>` +
    `<rect x="${n(-capW / 2)}" y="${n(-(top + stemH + capH))}" width="${n(capW)}" height="${n(capH)}" rx="${n(capH / 2)}" fill="${fill}"/>`
  );
}

// The sun and stopwatch in a -100..100 box, drawn for a mark of `markPx` pixels.
function sun(markPx, fill, face = 1) {
  const g = geometry(markPx);
  g.R *= face;
  const button = markPx >= 24;
  let s = "";
  for (const deg of [0, 45, 90, 135, 180, 225]) {
    const x = Math.cos(rad(deg));
    const y = Math.sin(rad(deg));
    s += capsule(x * g.ri, y * g.ri, x * g.ro, y * g.ro, g.rw, fill);
  }
  if (!button) {
    const inner = g.R - g.rw / 2;
    const outer = g.R + g.rw / 2 + (g.ro - g.ri) * 0.1;
    const x = Math.cos(rad(315));
    const y = Math.sin(rad(315));
    s += capsule(x * inner, y * inner, x * outer, y * outer, g.rw, fill);
  }
  s += crownPart(g.R, g.stemW, g.stemH, g.capW, g.capH, fill);
  if (button) {
    s += `<g transform="rotate(45)">${crownPart(g.R, g.btnStemW, g.btnStemH, g.btnW, g.btnH, fill)}</g>`;
  }
  s += `<circle r="${n(g.R)}" fill="${fill}"/>`;
  return s;
}

function hands(markPx, fill) {
  const g = geometry(markPx);
  const small = g.tier !== "lg";
  const end = (clock, length) => [
    Math.cos(rad(clock - 90)) * length,
    Math.sin(rad(clock - 90)) * length,
  ];
  const [hx, hy] = end(HANDS.hour, g.R * (small ? 0.38 : 0.34));
  const [mx, my] = end(HANDS.minute, g.R * (small ? 0.6 : 0.56));
  return capsule(0, 0, hx, hy, g.cw, fill) + capsule(0, 0, mx, my, g.cw, fill);
}

const svg = (attrs, body) =>
  `<svg xmlns="http://www.w3.org/2000/svg" ${attrs}>${body}</svg>\n`;

function markScale(size) {
  return MARK_SCALE.find(([max]) => size <= max)[1];
}

// The mark with the hands cut out, centered on the canvas.
function mark(size, markPx) {
  const offset = n((CANVAS - size) / 2);
  return (
    `<defs><mask id="hands"><rect x="-100" y="-100" width="200" height="200" fill="#fff"/>${hands(markPx, "#000")}</mask></defs>` +
    `<svg x="${offset}" y="${offset}" width="${n(size)}" height="${n(size)}" viewBox="-100 -100 200 200"><g mask="url(#hands)">${sun(markPx, BRAND)}</g></svg>`
  );
}

const canvas = (body) =>
  svg(
    `width="${CANVAS}" height="${CANVAS}" viewBox="0 0 ${CANVAS} ${CANVAS}"`,
    body,
  );

const roundedSquare = (offset, size, attrs) =>
  `<rect x="${n(offset)}" y="${n(offset)}" width="${n(size)}" height="${n(size)}" rx="${n(size * 0.225)}" ${attrs}/>`;

function windowsIcon(size) {
  const { tile, outline } = WINDOWS;
  const offset = (CANVAS - tile) / 2;
  const markSize = tile * markScale(size);
  const markPx = Math.round((size * markSize) / CANVAS);
  return canvas(
    roundedSquare(offset, tile, `fill="${TILE}"`) +
      (OUTLINE
        ? roundedSquare(
            offset + outline.width / 2,
            tile - outline.width,
            `fill="none" stroke="#000" stroke-opacity="${outline.opacity}" stroke-width="${outline.width}"`,
          )
        : "") +
      mark(markSize, markPx),
  );
}

function run(command, args, hint) {
  try {
    execFileSync(command, args, { stdio: ["ignore", "ignore", "inherit"] });
  } catch (error) {
    if (error.code === "ENOENT") {
      throw new Error(`${command} not found, ${hint}`);
    }
    throw error;
  }
}

function render(svgPath, size) {
  const png = svgPath.replace(/\.svg$/, ".png");
  run(
    "rsvg-convert",
    ["-w", `${size}`, "-h", `${size}`, svgPath, "-o", png],
    "install librsvg (brew install librsvg)",
  );
  return fs.readFileSync(png);
}

const srgb = (hex) =>
  `srgb:${[1, 3, 5].map((i) => (parseInt(hex.slice(i, i + 2), 16) / 255).toFixed(5)).join(",")},1.00000`;

// Icon Composer icon, masked and lit by macOS, compiled to Assets.car and a fallback .icns.
function macosIcon() {
  const dir = path.join(BUILD, "macos", `${MACOS_ICON}.icon`);
  fs.mkdirSync(path.join(dir, "Assets"), { recursive: true });
  fs.writeFileSync(
    path.join(dir, "Assets", "mark.svg"),
    canvas(mark(CANVAS * markScale(CANVAS), CANVAS)),
  );
  fs.writeFileSync(
    path.join(dir, "icon.json"),
    JSON.stringify(
      {
        fill: { solid: srgb(TILE) },
        groups: [{ layers: [{ "image-name": "mark.svg", name: "mark" }] }],
        "supported-platforms": { squares: ["macOS"] },
      },
      null,
      2,
    ),
  );
  run(
    "xcrun",
    [
      "actool",
      dir,
      "--compile",
      PACKAGING,
      "--app-icon",
      MACOS_ICON,
      "--platform",
      "macosx",
      "--target-device",
      "mac",
      "--minimum-deployment-target",
      "11.0",
      "--output-partial-info-plist",
      path.join(BUILD, "macos", "Info.plist"),
    ],
    "install Xcode",
  );
}

function ico(pngs) {
  const sizes = Object.keys(pngs).map(Number);
  const header = Buffer.alloc(6 + 16 * sizes.length);
  header.writeUInt16LE(1, 2);
  header.writeUInt16LE(sizes.length, 4);
  let offset = header.length;
  sizes.forEach((size, i) => {
    const entry = 6 + 16 * i;
    header.writeUInt8(size % 256, entry);
    header.writeUInt8(size % 256, entry + 1);
    header.writeUInt16LE(1, entry + 4);
    header.writeUInt16LE(32, entry + 6);
    header.writeUInt32LE(pngs[size].length, entry + 8);
    header.writeUInt32LE(offset, entry + 12);
    offset += pngs[size].length;
  });
  return Buffer.concat([header, ...sizes.map((size) => pngs[size])]);
}

function windowsPngs() {
  const dir = path.join(BUILD, "windows");
  fs.mkdirSync(dir, { recursive: true });
  const pngs = {};
  for (const size of WINDOWS.sizes) {
    const file = path.join(dir, `icon-${size}.svg`);
    fs.writeFileSync(file, windowsIcon(size));
    pngs[size] = render(file, size);
  }
  return pngs;
}

const logo = (markPx, face) =>
  svg('viewBox="-100 -100 200 200"', sun(markPx, BRAND, face));

fs.mkdirSync(PACKAGING, { recursive: true });
macosIcon();
fs.writeFileSync(path.join(PACKAGING, "nirvana.ico"), ico(windowsPngs()));
fs.writeFileSync(path.join(ASSETS, "logo.svg"), logo(24, LOGO_FACE));
fs.writeFileSync(path.join(ASSETS, "favicon.svg"), logo(16));
console.log(
  `wrote ${path.relative(ROOT, PACKAGING)}/{Assets.car,${MACOS_ICON}.icns,nirvana.ico}, logo.svg and favicon.svg, sources in ${path.relative(ROOT, BUILD)}`,
);
