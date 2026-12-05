import { useQuery } from '@tanstack/react-query';
import { useMemo } from 'react';
import { call, client } from '../api/client';
import { orderedSections, type SectionId } from './sections';

/**
 * The tabs to show, as the PC says (the manager chooses them). `null` until it answers: the panel then opens straight on the first one.
 * With no answer at all, every tab.
 */
export function useSections(): readonly SectionId[] | null {
  const layout = useQuery({ queryKey: ['layout'], queryFn: () => call(client.GET('/api/layout')), retry: false });
  const chosen = layout.data?.sections?.join(' ');
  const sections = useMemo(() => orderedSections(chosen?.split(' ')), [chosen]);
  return layout.isPending ? null : sections;
}
