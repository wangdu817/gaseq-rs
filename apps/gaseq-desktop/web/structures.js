"use strict";
/* Reviewed identification illustrations (not to scale / bond-angle claims).
 * Uses ONLY design-system CSS variables — zero raw color literals.
 */
window.GASEQ_STRUCTURES = (function () {
  const META = {
    CH4: { name: "Methane", kind: "Tetrahedral" },
    O2:  { name: "Oxygen", kind: "Diatomic · double bond" },
    N2:  { name: "Nitrogen", kind: "Diatomic · triple bond" },
    H2:  { name: "Hydrogen", kind: "Diatomic · single bond" },
    H2O: { name: "Water", kind: "Bent · triatomic" },
    CO:  { name: "Carbon monoxide", kind: "Diatomic · triple bond" },
    CO2: { name: "Carbon dioxide", kind: "Linear · double bonds" },
    NH3: { name: "Ammonia", kind: "Trigonal pyramidal" },
    Ar:  { name: "Argon", kind: "Monatomic noble gas" },
    He:  { name: "Helium", kind: "Monatomic noble gas" },
  };

  function defs(r, p, bg, fg) {
    return `<defs>
      <radialGradient id="st-heavy" cx=".32" cy=".22" r=".83">
        <stop stop-color="${fg}"/><stop offset=".2" stop-color="${p}"/>
        <stop offset=".72" stop-color="${p}" stop-opacity=".48"/>
        <stop offset=".94" stop-color="${bg}"/><stop offset="1" stop-color="${p}" stop-opacity=".7"/>
      </radialGradient>
      <radialGradient id="st-light" cx=".32" cy=".22" r=".83">
        <stop stop-color="${fg}"/><stop offset=".2" stop-color="${r}"/>
        <stop offset=".72" stop-color="${r}" stop-opacity=".48"/>
        <stop offset=".94" stop-color="${bg}"/><stop offset="1" stop-color="${r}" stop-opacity=".7"/>
      </radialGradient>
      <linearGradient id="st-bond"><stop stop-color="${r}"/><stop offset="1" stop-color="${p}"/></linearGradient>
    </defs>`;
  }

  function frame(r) {
    return `<g fill="none" stroke="${r}" stroke-width=".8" opacity=".33">
      <circle cx="120" cy="100" r="88" stroke-dasharray="2 5"/>
      <ellipse cx="120" cy="100" rx="113" ry="50" transform="rotate(-22 120 100)"/>
      <path d="M14 100h12m188 0h12M120 4v12m0 168v12"/>
    </g>`;
  }

  function sphere(x, y, rad, heavy, r, p, bg) {
    const grad = heavy ? "st-heavy" : "st-light";
    const stroke = heavy ? p : r;
    return `<circle cx="${x}" cy="${y}" r="${rad}" fill="${bg}"/>
      <circle cx="${x}" cy="${y}" r="${rad}" fill="url(#${grad})" stroke="${stroke}" stroke-width=".6"/>`;
  }

  function bond(x1, y1, x2, y2, w, fg) {
    return `<path d="M${x1} ${y1}L${x2} ${y2}" stroke="url(#st-bond)" stroke-width="${w}" stroke-linecap="round"/>
      <path d="M${x1} ${y1 - 1.8}L${x2} ${y2 - 1.8}" stroke="${fg}" opacity=".45" stroke-width="1.4"/>`;
  }

  function multiBond(x1, y1, x2, y2, count, fg) {
    const dx = x2 - x1, dy = y2 - y1;
    const len = Math.hypot(dx, dy) || 1;
    const nx = -dy / len, ny = dx / len;
    const offs = count === 1 ? [0] : count === 2 ? [-7.5, 7.5] : [-10, 0, 10];
    const w = count === 1 ? 10 : count === 2 ? 7 : 5.5;
    return offs.map(o => bond(x1 + nx * o, y1 + ny * o, x2 + nx * o, y2 + ny * o, w, fg)).join("");
  }

  function svgFor(rawName) {
    if (!META[rawName]) return null;
    const r = "var(--accent)", p = "var(--product)", bg = "var(--bg-table-solid)", fg = "var(--text)";
    let body = "";
    switch (rawName) {
      case "CH4": {
        const pts = [[64, 55], [166, 27], [179, 141], [87, 168]];
        body = pts.map(([x, y]) => bond(x, y, 120, 100, 9, fg)).join("")
          + sphere(120, 100, 31, true, r, p, bg)
          + pts.map(([x, y], j) => sphere(x, y, j < 2 ? 16 : 20, false, r, p, bg)).join("");
        break;
      }
      case "O2":
        body = multiBond(73, 120, 166, 80, 2, fg)
          + sphere(73, 120, 34, false, r, p, bg)
          + sphere(166, 80, 34, false, r, p, bg);
        break;
      case "N2":
        body = multiBond(73, 120, 166, 80, 3, fg)
          + sphere(73, 120, 34, false, r, p, bg)
          + sphere(166, 80, 34, false, r, p, bg);
        break;
      case "H2":
        body = multiBond(82, 114, 158, 86, 1, fg)
          + sphere(82, 114, 24, false, r, p, bg)
          + sphere(158, 86, 24, false, r, p, bg);
        break;
      case "H2O":
        body = bond(68, 134, 120, 82, 8, fg)
          + bond(172, 134, 120, 82, 8, fg)
          + sphere(120, 82, 33, true, r, p, bg)
          + sphere(68, 134, 20, false, r, p, bg)
          + sphere(172, 134, 20, false, r, p, bg);
        break;
      case "CO":
        body = multiBond(74, 118, 166, 82, 3, fg)
          + sphere(74, 118, 30, true, r, p, bg)
          + sphere(166, 82, 34, false, r, p, bg);
        break;
      case "CO2":
        body = multiBond(54, 100, 120, 100, 2, fg)
          + multiBond(120, 100, 186, 100, 2, fg)
          + sphere(120, 100, 29, true, r, p, bg)
          + sphere(54, 100, 27, false, r, p, bg)
          + sphere(186, 100, 27, false, r, p, bg);
        break;
      case "NH3": {
        const pts = [[68, 140], [120, 158], [172, 140]];
        body = pts.map(([x, y]) => bond(x, y, 120, 82, 7.5, fg)).join("")
          + sphere(120, 82, 31, true, r, p, bg)
          + pts.map(([x, y], j) => sphere(x, y, j === 1 ? 20 : 17, false, r, p, bg)).join("");
        break;
      }
      case "Ar":
        body = `<circle cx="120" cy="100" r="58" fill="none" stroke="${r}" stroke-width="1" stroke-dasharray="4 4" opacity=".45"/>`
          + sphere(120, 100, 42, false, r, p, bg);
        break;
      case "He":
        body = `<circle cx="120" cy="100" r="46" fill="none" stroke="${r}" stroke-width="1" stroke-dasharray="4 4" opacity=".45"/>`
          + sphere(120, 100, 30, false, r, p, bg);
        break;
    }
    return `<svg id="mol" viewBox="0 0 240 200" aria-label="${rawName} reviewed molecular illustration">${defs(r, p, bg, fg)}${frame(r)}${body}</svg>`;
  }

  return { META, has: k => Boolean(META[k]), svgFor };
})();
