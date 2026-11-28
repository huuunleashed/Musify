import { describe, expect, it } from 'vitest';
import { placementFor } from './Popover';

const viewport = { width: 1000, height: 800 };

describe('placementFor', () => {
  it('hangs below a trigger in the upper part of the viewport, right edges aligned', () => {
    expect(placementFor({ top: 100, bottom: 140, right: 900 }, viewport)).toEqual({
      top: 148,
      right: 100,
    });
  });

  it('opens upward when the trigger is low on the screen', () => {
    expect(placementFor({ top: 700, bottom: 740, right: 900 }, viewport)).toEqual({
      bottom: 108,
      right: 100,
    });
  });

  it('never hugs the viewport edge', () => {
    expect(placementFor({ top: 10, bottom: 50, right: 1000 }, viewport).right).toBe(8);
  });
});
