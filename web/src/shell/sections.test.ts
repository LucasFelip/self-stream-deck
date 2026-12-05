import { describe, expect, it } from 'vitest';
import { orderedSections } from './sections';

describe('orderedSections', () => {
  const all = ['apps', 'windows', 'sound', 'pc', 'power'];

  it('keeps the chosen tabs in their order', () => {
    expect(orderedSections(['sound', 'apps'])).toEqual(['sound', 'apps']);
    expect(orderedSections(['apps'])).toEqual(['apps']);
  });

  it('shows every tab when the list says nothing usable', () => {
    expect(orderedSections(undefined)).toEqual(all);
    expect(orderedSections([])).toEqual(all);
    expect(orderedSections(['sound'])).toEqual(all);
  });

  it('leaves out what it does not know and repeats', () => {
    expect(orderedSections(['apps', 'camera', 'pc', 'pc'])).toEqual(['apps', 'pc']);
  });
});
