import { useEffect, useRef, type CSSProperties } from 'react';
import { useMotion, useReducedMotion, type PlayerBackdrop as Style } from '@/design/motion';
import { addLightnessSource, canvasLightness, parseColor } from '@/glass';
import { requestAnalyser } from './equalizerStore';
import { usePlayer } from './store';

const BLOBS = 5;

/**
 * Follows the music: each frame reads how much low and middle energy there is
 * and swells the blobs with it. Only while playing and visible; at rest the blobs
 * settle back.
 */
function usePulse(active: boolean, strength: number) {
  const playing = usePlayer((state) => state.status === 'playing');
  const blobs = useRef<(HTMLSpanElement | null)[]>([]);
  useEffect(() => {
    const elements = blobs.current;
    const reset = () => {
      for (const blob of elements) if (blob) blob.style.scale = '';
    };
    if (!active || !playing) {
      reset();
      return;
    }
    const analyser = requestAnalyser();
    if (!analyser) return;
    const bins = new Uint8Array(analyser.frequencyBinCount);
    // Bin width is sampleRate / fftSize: about 23 Hz at 48 kHz.
    const hz = analyser.context.sampleRate / analyser.fftSize;
    const bassEnd = Math.max(2, Math.round(160 / hz));
    const midEnd = Math.max(bassEnd + 2, Math.round(2000 / hz));
    let bass = 0;
    let mid = 0;
    let frame = 0;
    const average = (from: number, to: number) => {
      let sum = 0;
      for (let index = from; index < to; index += 1) sum += bins[index] ?? 0;
      return sum / ((to - from) * 255);
    };
    const tick = () => {
      frame = requestAnimationFrame(tick);
      if (document.visibilityState !== 'visible') return;
      analyser.getByteFrequencyData(bins);
      // Quick to rise, slower to fall, like a meter.
      const nextBass = average(1, bassEnd);
      const nextMid = average(bassEnd, midEnd);
      bass = nextBass > bass ? nextBass * 0.6 + bass * 0.4 : bass * 0.9 + nextBass * 0.1;
      mid = nextMid > mid ? nextMid * 0.5 + mid * 0.5 : mid * 0.92 + nextMid * 0.08;
      elements.forEach((blob, index) => {
        if (!blob) return;
        const energy = index % 2 === 0 ? bass : mid;
        blob.style.scale = String(0.9 + energy * (0.55 + strength * 0.45));
      });
    };
    frame = requestAnimationFrame(tick);
    return () => {
      cancelAnimationFrame(frame);
      reset();
    };
  }, [active, playing, strength]);
  return blobs;
}

/** Tells glass in the player how light its backdrop is: the canvas, coloured by the art. */
function usePlayerLightness(strength: number) {
  useEffect(
    () =>
      addLightnessSource({
        z: 10,
        bounds: () => null,
        sample: () => {
          const style = getComputedStyle(document.documentElement);
          let sum = 0;
          for (const name of ['--art-1', '--art-2', '--art-3', '--art-4']) {
            sum += parseColor(style.getPropertyValue(name))?.lightness ?? 0.6;
          }
          const weight = 0.5 * strength;
          return canvasLightness() * (1 - weight) + (sum / 4) * weight;
        },
      }),
    [strength],
  );
}

/**
 * The colour behind the player, from the artwork's palette (--art-*). Its style,
 * tempo and strength are the listener's (design/motion.ts); with motion reduced
 * it holds still.
 */
export function PlayerBackdrop() {
  const chosen = useMotion((state) => state.player);
  const speed = useMotion((state) => state.speed);
  const strength = useMotion((state) => state.strength);
  const reduced = useReducedMotion();
  const style: Style = reduced ? 'still' : chosen;
  const blobs = usePulse(style === 'pulse', strength);
  usePlayerLightness(strength);

  return (
    <div
      aria-hidden="true"
      data-style={style}
      className="np-backdrop"
      style={{ '--np-speed': speed, '--np-strength': strength } as CSSProperties}
    >
      {style === 'flow' && <div className="np-swirl" />}
      {Array.from({ length: BLOBS }, (_, index) => (
        <span
          key={index}
          ref={(node) => {
            blobs.current[index] = node;
          }}
          className="np-blob"
        />
      ))}
      <div className="aurora-grain" />
    </div>
  );
}
