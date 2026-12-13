// The Sufe mark: a paper kite on a warm tile. This file is the only place the
// logo is drawn. The in-app mark, the favicon and every packaged app icon are
// produced from it (see scripts/brand-icons.mjs).
const KITE_BODY = "M0-150 94-42 0 158-94-42z";
const KITE_SHADE = "M0-150 94-42 0 158z";
const KITE_STRING = "M212 346c-8 50-70 38-84 86";

function kite(lit: string, shade: string, line: string): string {
  return `<g transform="translate(290 204) rotate(28)">
<path d="${KITE_BODY}" fill="${lit}" stroke="${lit}" stroke-width="32" stroke-linejoin="round"/>
<path d="${KITE_SHADE}" fill="${shade}" stroke="${shade}" stroke-width="32" stroke-linejoin="round"/>
</g>
<path d="${KITE_STRING}" fill="none" stroke="${line}" stroke-width="22" stroke-linecap="round"/>`;
}

/** Inner markup of the full-colour tile in a 512 box. `id` keeps gradient and
 *  clip ids unique when several marks are on one page. */
export function markTile(id: string): string {
  return `<defs>
<linearGradient id="${id}-g" x1=".1" y1="0" x2=".9" y2="1"><stop offset="0" stop-color="#F9BE8F"/><stop offset="1" stop-color="#EE8262"/></linearGradient>
<clipPath id="${id}-c"><rect width="512" height="512" rx="116"/></clipPath>
<filter id="${id}-f" x="-20%" y="-20%" width="140%" height="150%"><feDropShadow dx="0" dy="10" stdDeviation="12" flood-color="#B4472A" flood-opacity=".28"/></filter>
</defs>
<g clip-path="url(#${id}-c)">
<rect width="512" height="512" fill="url(#${id}-g)"/>
<g filter="url(#${id}-f)">${kite("#FFFBF4", "#FFE3CB", "#FFFBF4")}</g>
</g>`;
}

/** A complete SVG document of the tile. `inset` leaves a transparent margin,
 *  as desktop launchers expect. */
export function markDocument(size = 512, inset = 0): string {
  const scale = (size - inset * 2) / 512;
  return `<svg xmlns="http://www.w3.org/2000/svg" width="${size}" height="${size}" viewBox="0 0 ${size} ${size}"><g transform="translate(${inset} ${inset}) scale(${scale})">${markTile("sufe")}</g></svg>\n`;
}
