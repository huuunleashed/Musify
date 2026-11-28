/**
 * Shared registry of SVG filters used as `backdrop-filter: url(#id)`.
 *
 * Every distinct glass geometry gets one `<filter>`, reference-counted so
 * elements of the same size share it and unused ones are removed.
 */

const SVG_NS = 'http://www.w3.org/2000/svg';

export interface RefractionFilterSpec {
  /** Displacement map as a data URL. */
  mapUrl: string;
  width: number;
  height: number;
  /** `<feDisplacementMap scale>` for the green channel. */
  scale: number;
  /** Fractional spread between red and blue (0 = no fringing). */
  dispersion: number;
}

interface Entry {
  id: string;
  refs: number;
  node: SVGFilterElement;
}

const entries = new Map<string, Entry>();
let defs: SVGDefsElement | null = null;
let sequence = 0;

function ensureDefs(): SVGDefsElement {
  if (defs?.isConnected) return defs;
  const svg = document.createElementNS(SVG_NS, 'svg');
  svg.setAttribute('aria-hidden', 'true');
  svg.setAttribute('width', '0');
  svg.setAttribute('height', '0');
  svg.style.cssText = 'position:fixed;width:0;height:0;overflow:hidden;pointer-events:none';
  defs = document.createElementNS(SVG_NS, 'defs');
  svg.append(defs);
  document.body.append(svg);
  return defs;
}

function el<K extends keyof SVGElementTagNameMap>(
  name: K,
  attrs: Record<string, string | number>,
): SVGElementTagNameMap[K] {
  const node = document.createElementNS(SVG_NS, name);
  for (const [key, value] of Object.entries(attrs)) node.setAttribute(key, String(value));
  return node;
}

/** Keeps one colour channel and alpha. */
const CHANNEL_MATRIX = {
  r: '1 0 0 0 0  0 0 0 0 0  0 0 0 0 0  0 0 0 1 0',
  g: '0 0 0 0 0  0 1 0 0 0  0 0 0 0 0  0 0 0 1 0',
  b: '0 0 0 0 0  0 0 0 0 0  0 0 1 0 0  0 0 0 1 0',
} as const;

function buildFilter(id: string, spec: RefractionFilterSpec): SVGFilterElement {
  const { mapUrl, width, height, scale, dispersion } = spec;
  const filter = el('filter', {
    id,
    x: 0,
    y: 0,
    width,
    height,
    filterUnits: 'userSpaceOnUse',
    primitiveUnits: 'userSpaceOnUse',
    'color-interpolation-filters': 'sRGB',
  });

  filter.append(
    el('feImage', {
      href: mapUrl,
      x: 0,
      y: 0,
      width,
      height,
      preserveAspectRatio: 'none',
      result: 'map',
    }),
  );

  const displace = (factor: number, result: string) =>
    el('feDisplacementMap', {
      in: 'SourceGraphic',
      in2: 'map',
      scale: scale * factor,
      xChannelSelector: 'R',
      yChannelSelector: 'G',
      result,
    });

  if (dispersion <= 0) {
    filter.append(displace(1, 'out'));
    return filter;
  }

  // Red bends least and blue most, as in real glass: displace each channel by
  // a slightly different amount, then add the three back together.
  filter.append(
    displace(1 - dispersion, 'dr'),
    el('feColorMatrix', { in: 'dr', type: 'matrix', values: CHANNEL_MATRIX.r, result: 'r' }),
    displace(1, 'dg'),
    el('feColorMatrix', { in: 'dg', type: 'matrix', values: CHANNEL_MATRIX.g, result: 'g' }),
    displace(1 + dispersion, 'db'),
    el('feColorMatrix', { in: 'db', type: 'matrix', values: CHANNEL_MATRIX.b, result: 'b' }),
    el('feBlend', { in: 'r', in2: 'g', mode: 'screen', result: 'rg' }),
    el('feBlend', { in: 'rg', in2: 'b', mode: 'screen', result: 'out' }),
  );
  return filter;
}

/** Returns the id of a filter for `key`, creating it on first use. */
export function acquireFilter(key: string, build: () => RefractionFilterSpec): string {
  const existing = entries.get(key);
  if (existing) {
    existing.refs += 1;
    return existing.id;
  }
  sequence += 1;
  const id = `lg-${sequence.toString(36)}`;
  const node = buildFilter(id, build());
  ensureDefs().append(node);
  entries.set(key, { id, refs: 1, node });
  return id;
}

export function releaseFilter(key: string): void {
  const entry = entries.get(key);
  if (!entry) return;
  entry.refs -= 1;
  if (entry.refs > 0) return;
  entry.node.remove();
  entries.delete(key);
}

/** For tests and diagnostics. */
export function filterCount(): number {
  return entries.size;
}
