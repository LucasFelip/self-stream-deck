/** The tabs screen without the screen: moving a tab, showing and hiding one. Apps is always among them. */
import { SECTIONS, type SectionId } from '../../shell/sections';

export const DEFAULT_TABS: readonly SectionId[] = SECTIONS.map((section) => section.id);

/** The tab at the place of another: the ones in between shift towards where it came from. */
export function moved(shown: readonly SectionId[], id: SectionId, to: number): SectionId[] {
  const from = shown.indexOf(id);
  if (from === -1) return [...shown];
  const target = Math.min(shown.length - 1, Math.max(0, to));
  const next = shown.filter((tab) => tab !== id);
  next.splice(target, 0, id);
  return next;
}

/** Hidden: out of the list. Shown again: at the end. Apps stays whatever is asked. */
export function toggled(shown: readonly SectionId[], id: SectionId): SectionId[] {
  if (id === 'apps') return [...shown];
  return shown.includes(id) ? shown.filter((tab) => tab !== id) : [...shown, id];
}

export const hiddenTabs = (shown: readonly SectionId[]): SectionId[] => DEFAULT_TABS.filter((tab) => !shown.includes(tab));

export const sameTabs = (a: readonly SectionId[], b: readonly SectionId[]): boolean => a.length === b.length && a.every((tab, index) => tab === b[index]);
