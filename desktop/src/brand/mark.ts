// The Sufe mark: the initial S drawn as one soft stroke that fades toward its
// tail, on a warm tile. This file is the only place the logo is drawn. The
// in-app mark, the favicon and every packaged app icon are produced from it
// (see scripts/brand-icons.mjs).
const S_STROKE = "M336 176c-12-30-42-48-80-48-48 0-82 26-82 64 0 80 164 48 164 128 0 38-34 64-82 64-40 0-70-18-82-50";

function flow(id: string, from: string, to: string): string {
  return `<linearGradient id="${id}-s" x1="0" y1="0" x2="0" y2="1"><stop offset=".3" stop-color="${from}"/><stop offset=".78" stop-color="${to}"/></linearGradient>
<path d="${S_STROKE}" fill="none" stroke="url(#${id}-s)" stroke-width="60" stroke-linecap="round"/>`;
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
<g filter="url(#${id}-f)">${flow(id, "#FFFBF4", "rgba(255,251,244,.66)")}</g>
</g>`;
}

/** A complete SVG document of the tile. `inset` leaves a transparent margin,
 *  as desktop launchers expect. */
export function markDocument(size = 512, inset = 0): string {
  const scale = (size - inset * 2) / 512;
  return `<svg xmlns="http://www.w3.org/2000/svg" width="${size}" height="${size}" viewBox="0 0 ${size} ${size}"><g transform="translate(${inset} ${inset}) scale(${scale})">${markTile("sufe")}</g></svg>\n`;
}
