import { describe, expect, it } from 'vitest';
import { pagerRoom, previewLayout } from './previewModel';

describe('the preview', () => {
  it('takes the rail, the bar and the strip off the screen', () => {
    expect(pagerRoom('landscape')).toEqual({ width: 843, height: 412 });
    expect(pagerRoom('portrait')).toEqual({ width: 412, height: 815 });
  });

  it('keeps every key on one page, in seven columns lying down', () => {
    for (const keys of [4, 13, 30]) {
      const lying = previewLayout(keys, 'landscape').fit;
      expect(lying.cols).toBe(7);
      expect(lying.cols * lying.rows).toBeGreaterThan(keys);
      const upright = previewLayout(keys, 'portrait').fit;
      expect(upright.cols * upright.rows).toBeGreaterThan(keys);
    }
  });
});
