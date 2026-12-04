/** The destinations of the rail/bar, in order (SECTIONS in the old pager.js). The id is also the page's `data-section`. */
export const SECTIONS = [
  { id: 'apps', label: 'Apps', icon: 'grid' },
  { id: 'windows', label: 'Janelas', icon: 'windows' },
  { id: 'sound', label: 'Som', icon: 'speaker' },
  { id: 'pc', label: 'PC', icon: 'pc' },
  { id: 'power', label: 'Energia', icon: 'power' },
] as const;

export type SectionId = (typeof SECTIONS)[number]['id'];

const isSectionId = (id: string): id is SectionId => SECTIONS.some((section) => section.id === id);

/** The chosen tabs in their order; every tab when the list says nothing usable (an unknown id is left out, Apps is never missing). */
export function orderedSections(chosen: readonly string[] | undefined): SectionId[] {
  const known = [...new Set((chosen ?? []).filter(isSectionId))];
  return known.includes('apps') ? known : SECTIONS.map((section) => section.id);
}
