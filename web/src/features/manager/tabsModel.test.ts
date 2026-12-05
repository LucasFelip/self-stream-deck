import { describe, expect, it } from 'vitest';
import { DEFAULT_TABS, hiddenTabs, moved, sameTabs, toggled } from './tabsModel';

describe('tabs', () => {
  it('moves a tab to a place, keeping the others in order', () => {
    expect(moved(['apps', 'windows', 'sound'], 'sound', 0)).toEqual(['sound', 'apps', 'windows']);
    expect(moved(['apps', 'windows', 'sound'], 'apps', 1)).toEqual(['windows', 'apps', 'sound']);
    expect(moved(['apps', 'windows'], 'apps', 9)).toEqual(['windows', 'apps']);
    expect(moved(['apps', 'windows'], 'windows', -3)).toEqual(['windows', 'apps']);
    expect(moved(['apps'], 'power', 0)).toEqual(['apps']);
  });

  it('hides a tab, shows it again at the end, and never loses Apps', () => {
    expect(toggled(['apps', 'sound', 'pc'], 'sound')).toEqual(['apps', 'pc']);
    expect(toggled(['pc', 'apps'], 'sound')).toEqual(['pc', 'apps', 'sound']);
    expect(toggled(['pc', 'apps'], 'apps')).toEqual(['pc', 'apps']);
  });

  it('lists the hidden ones in their usual order', () => {
    expect(hiddenTabs(['power', 'apps'])).toEqual(['windows', 'sound', 'pc']);
    expect(hiddenTabs(DEFAULT_TABS)).toEqual([]);
    expect(sameTabs(['apps', 'pc'], ['apps', 'pc'])).toBe(true);
    expect(sameTabs(['apps', 'pc'], ['pc', 'apps'])).toBe(false);
  });
});
