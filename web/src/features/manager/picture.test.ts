import { describe, expect, it } from 'vitest';
import { placeInSquare } from './picture';

describe('placeInSquare', () => {
  it('shrinks a large picture to 256 keeping its shape, centred', () => {
    expect(placeInSquare(1024, 512)).toEqual({ side: 256, x: 0, y: 64, width: 256, height: 128 });
    expect(placeInSquare(300, 900)).toEqual({ side: 256, x: 85, y: 0, width: 85, height: 256 });
    expect(placeInSquare(256, 256)).toEqual({ side: 256, x: 0, y: 0, width: 256, height: 256 });
  });

  it('never enlarges a small one', () => {
    expect(placeInSquare(32, 32)).toEqual({ side: 32, x: 0, y: 0, width: 32, height: 32 });
    expect(placeInSquare(48, 16)).toEqual({ side: 48, x: 0, y: 16, width: 48, height: 16 });
  });

  it('keeps at least one pixel of a very thin picture, inside the square', () => {
    expect(placeInSquare(4000, 2)).toEqual({ side: 256, x: 0, y: 127, width: 256, height: 1 });
  });
});
