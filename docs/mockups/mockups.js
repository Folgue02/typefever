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
  userplus: "e4d0", trophy: "e67e", key: "e2d6", copy: "e1ca", caretr: "e13a", caretl: "e138",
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
const KEY_SYMBOLS = { tab: "e064", shift: "e52e", left: "e058", right: "e06c", up: "e08e", down: "e03e", backspace: "e0ae", space: "" };

// Enter is drawn as an ISO Enter key: an inverted L, the narrow stem at the
// bottom right. Face over a darker lip, like the other caps.
function enterKey(onAccent) {
  const w = 36, h = 26, stem = 12, top = 12, r = 4;
  const path = (dy) =>
    `M ${r} ${dy} H ${w - r} Q ${w} ${dy} ${w} ${dy + r} V ${h - r + dy} Q ${w} ${h + dy} ${w - r} ${h + dy} ` +
    `H ${stem + r} Q ${stem} ${h + dy} ${stem} ${h - r + dy} V ${top + dy} H ${r} Q 0 ${top + dy} 0 ${top - r + dy} V ${r + dy} Q 0 ${dy} ${r} ${dy} Z`;
  const face = onAccent ? "color-mix(in srgb, var(--accent) 80%, #fff 25%)" : "color-mix(in srgb, var(--card) 72%, var(--text) 12%)";
  const lip = onAccent ? "color-mix(in srgb, var(--accent) 55%, var(--bg))" : "color-mix(in srgb, var(--bg) 70%, var(--card))";
  const ink = onAccent ? "var(--bg)" : "color-mix(in srgb, var(--text) 80%, transparent)";
  const edge = onAccent ? "rgb(0 0 0 / 25%)" : "rgb(236 238 243 / 16%)";
  return `<svg class="enter-cap" width="${w}" height="${h + 3}" viewBox="-0.5 -0.5 ${w + 1} ${h + 4}" aria-label="enter">` +
    `<path d="${path(3)}" fill="${lip}"/><path d="${path(0)}" fill="${face}" stroke="${edge}"/>` +
    `<text x="${(stem + w) / 2}" y="${top + 9}" text-anchor="middle" font-size="12" fill="${ink}" font-family="Phosphor-Bold">\ue044</text></svg>`;
}

function keycaps() {
  document.querySelectorAll("kbd:not([data-raw])").forEach((k) => {
    const t = k.textContent.trim().toLowerCase();
    if (t === "enter" || t === "↵") {
      k.outerHTML = enterKey(!!k.closest(".btn.primary"));
    } else if (t in KEY_SYMBOLS) {
      const cp = KEY_SYMBOLS[t];
      k.textContent = cp ? String.fromCodePoint(parseInt(cp, 16)) : "";
      k.classList.add(cp ? "sym" : "space");
    }
  });
}

applyPalette();
document.addEventListener("DOMContentLoaded", () => {
  background();
  glyphs();
  keycaps();
});
