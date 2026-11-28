import type { CSSProperties } from 'react';
import { accentHue, accentPalette, toneOf, type Accent, type Scheme } from '@/design/theme';
import './mini-app.css';

export interface MiniPicture {
  src: string;
  focus: string;
}

interface MiniAppProps {
  scheme: Scheme;
  accent: Accent;
  /** A wallpaper behind the app, or null for the aurora. */
  picture: MiniPicture | null;
  /** The wallpaper's scrim strength, 0–1. */
  dim: number;
  /** Cover art for the shelf; missing ones are drawn in the accent's colours. */
  art: readonly string[];
  className?: string;
}

const SHELF = [0, 1, 2, 3, 4] as const;
/** "Follow the artwork" draws in the artwork's own colours, whatever the page's accent. */
const ART_LIGHTS = ['var(--art-1)', 'var(--art-2)', 'var(--art-3)', 'var(--art-4)'] as const;

/**
 * A miniature of the app — nav, a shelf, the player dock — in a given scheme,
 * accent and backdrop. It carries the scheme's data attributes, so the real
 * tokens draw it (themes.css); sizes are in container units, so it scales with
 * its card. Decorative: the card around it names what it shows.
 */
export function MiniApp({ scheme, accent, picture, dim, art, className = '' }: MiniAppProps) {
  const lights = accentPalette(accent)?.lights ?? ART_LIGHTS;
  const style = {
    '--accent-h': accentHue(accent) ?? 'var(--art-hue)',
    '--m1': lights[0],
    '--m2': lights[1],
    '--m3': lights[2],
    '--m4': lights[3],
    '--mini-dim': dim,
  } as CSSProperties;

  return (
    <span
      aria-hidden="true"
      data-theme={scheme}
      data-tone={toneOf(scheme)}
      data-accent={accent}
      style={style}
      className={`mini-app ${className}`}
    >
      {picture ? (
        <>
          <img
            src={picture.src}
            alt=""
            loading="lazy"
            decoding="async"
            className="mini-backdrop"
            style={{ objectPosition: picture.focus }}
          />
          <span className="mini-scrim" />
        </>
      ) : (
        <span className="mini-backdrop mini-aurora" />
      )}

      <span className="mini-glass mini-nav">
        <span className="mini-pill is-active" />
        <span className="mini-pill" />
        <span className="mini-pill" />
        <span className="mini-pill" />
      </span>

      <span className="mini-heading" />
      <span className="mini-shelf">
        {SHELF.map((index) => {
          const cover = art[index];
          return (
            <span key={index} className="mini-tile">
              <span className="mini-cover" style={{ '--i': index } as CSSProperties}>
                {cover && <img src={cover} alt="" loading="lazy" decoding="async" />}
              </span>
              <span className={`mini-line ${index === 0 ? 'is-playing' : ''}`} />
              <span className="mini-line is-faint" />
            </span>
          );
        })}
      </span>

      <span className="mini-glass mini-dock">
        <span className="mini-cover is-small" style={{ '--i': 0 } as CSSProperties}>
          {art[0] && <img src={art[0]} alt="" loading="lazy" decoding="async" />}
        </span>
        <span className="mini-dock-text">
          <span className="mini-line" />
          <span className="mini-line is-faint" />
        </span>
        <span className="mini-play" />
        <span className="mini-progress" />
      </span>
    </span>
  );
}
