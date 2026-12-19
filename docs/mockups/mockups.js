// Shared bits for the mockups: palette presets from settings.rs, the
// background line art, and Phosphor glyphs by name.

const PALETTES = {
  nebula: { bg: "#07070d", card: "#12121c", accent: "#8f8cff", lines: ["#3b5bff", "#9b4dff", "#ff4fa3"] },
  ember: { bg: "#0b0807", card: "#18120f", accent: "#ffb454", lines: ["#ff3d2e", "#ff8a2b", "#ffd166"] },
  lagoon: { bg: "#050b0e", card: "#0e181c", accent: "#4fe3c1", lines: ["#0077ff", "#00c2d1", "#4fffb0"] },
  aurora: { bg: "#06090a", card: "#101618", accent: "#7dffb3", lines: ["#00ff9d", "#00b3ff", "#b44dff"] },
  rose: { bg: "#0d0709", card: "#1a1013", accent: "#ff8fb1", lines: ["#ff3f7f", "#ff9a8b", "#c86bff"] },
  graphite: { bg: "#09090a", card: "#161618", accent: "#e6e6e6", lines: ["#5a5a66", "#a0a0b0", "#f0f0f5"] },
};

// Phosphor Bold codepoints (egui-phosphor 0.15 codepoints.rs).
const GLYPHS = {
  house: "e2c2", users3: "e68e", confetti: "e81a", handshake: "e582", sword: "e5ba", shield: "e40a",
  flag: "ea38", lightning: "e2de", shuffle: "e422", timer: "e492", crown: "e614", chat: "e168",
  check: "e182", checksq: "e186", hourglass: "e2b2", play: "e3d0", signout: "e42a", plane: "e398",
  userplus: "e4d0", gauge: "e628", flagcheck: "ea38", road: "e838", crosshair: "e1d6", ranking: "ed62", star: "e46a", chartup: "e156", medal2: "e320", minus: "e32a", plus: "e3d4", trophy: "e67e", key: "e2d6", copy: "e1ca", caretr: "e13a", caretl: "e138",
  arrowslr: "e0a0", gear: "e270", chart: "e156", target: "e47c", retry: "e038", stop: "e46e",
  user: "e4c2", globe: "e288", medal: "e320", x: "e4f6", dots: "e208", arrowr: "e06c",
  lock: "e308", move: "e0a4", keyboard: "e2d8", ghost: "e62a", film: "e792", users: "e4d6",
};

function applyPalette() {
  const p = PALETTES[new URLSearchParams(location.search).get("p") || ""];
  if (!p) return;
  const r = document.documentElement.style;
  r.setProperty("--bg", p.bg);
  r.setProperty("--card", p.card);
  r.setProperty("--accent", p.accent);
  r.setProperty("--l1", p.lines[0]);
  r.setProperty("--l2", p.lines[1]);
  r.setProperty("--l3", p.lines[2]);
}

function background() {
  const bg = document.createElement("div");
  bg.className = "bg";
  const paths = [];
  for (let k = 0; k < 3; k++) {
    for (let j = 0; j < 9; j++) {
      const y = 260 + k * 170 + j * 5;
      const a = 120 - k * 60 + j * 3;
      paths.push(
        `<path d="M -100 ${y} C 400 ${y - a}, 800 ${y + a * 1.4}, 1300 ${y - a * 0.4} S 1900 ${y + a}, 2100 ${y}" ` +
          `stroke="url(#g${k})" stroke-width="${j === 4 ? 1.6 : 0.7}" fill="none" opacity="${0.25 + 0.08 * (4 - Math.abs(4 - j))}"/>`
      );
    }
  }
  bg.innerHTML =
    `<svg viewBox="0 0 2000 1000" preserveAspectRatio="none"><defs>` +
    [0, 1, 2]
      .map(
        (k) =>
          `<linearGradient id="g${k}"><stop offset="0" stop-color="var(--l${k + 1})" stop-opacity="0"/>` +
          `<stop offset=".5" stop-color="var(--l${((k + 1) % 3) + 1})"/><stop offset="1" stop-color="var(--l${k + 1})" stop-opacity="0"/></linearGradient>`
      )
      .join("") +
    `</defs>${paths.join("")}</svg>`;
  document.body.prepend(bg);
}

// <i data-i="crown"></i>  ->  the glyph.
function glyphs() {
  document.querySelectorAll("[data-i]").forEach((el) => {
    el.classList.add("i");
    el.textContent = String.fromCodePoint(parseInt(GLYPHS[el.dataset.i], 16));
  });
}

// Key labels as symbols, like the legends on a real keyboard. Drawn with
// Phosphor Bold glyphs (the game already embeds the font), not text arrows.
const KEY_SYMBOLS = { enter: "e044", tab: "e064", shift: "e52e", left: "e058", right: "e06c", up: "e08e", down: "e03e", backspace: "e0ae" };

function keycaps() {
  document.querySelectorAll("kbd:not([data-raw])").forEach((k) => {
    const t = k.textContent.trim().toLowerCase();
    if (t === "space") {
      // A wide cap with a small drawn bracket (no glyph for it in Phosphor).
      k.innerHTML = '<span class="space-mark"></span>';
      k.classList.add("space");
    } else if (t in KEY_SYMBOLS) {
      k.textContent = String.fromCodePoint(parseInt(KEY_SYMBOLS[t], 16));
      k.classList.add("sym");
      if (t === "enter") k.classList.add("enter");
    }
  });
}

applyPalette();
document.addEventListener("DOMContentLoaded", () => {
  background();
  glyphs();
  keycaps();
  if (new URLSearchParams(location.search).has("dialog")) document.body.classList.add("dialog");
});
