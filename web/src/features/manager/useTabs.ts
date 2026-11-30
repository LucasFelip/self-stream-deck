import { useQuery, useQueryClient } from '@tanstack/react-query';
import { useState } from 'react';
import { call, client } from '../../api/client';
import { errorText } from '../../lib/errors';
import { orderedSections, type SectionId } from '../../shell/sections';
import { saveSections } from './api';
import { Refused, refusalText } from './model';
import { sameTabs } from './tabsModel';

const SCHEDULED = 'Há um desligamento, reinício ou outra ação de energia agendada. Cancele a contagem antes de esconder a aba Energia.';

/** The tabs the PC shows now, and how to change them: each change goes to the PC at once, and what is on screen is what the PC kept. */
export function useTabs() {
  const queryClient = useQueryClient();
  const layout = useQuery({ queryKey: ['layout'], queryFn: () => call(client.GET('/api/layout')), retry: false });
  // what was asked for and not answered yet
  const [asked, setAsked] = useState<readonly SectionId[] | null>(null);
  const [problem, setProblem] = useState<string | null>(null);
  const saved = orderedSections(layout.data?.sections);

  const save = async (next: readonly SectionId[]) => {
    if (asked || sameTabs(next, saved)) return;
    setAsked(next);
    setProblem(null);
    try {
      await saveSections([...next], layout.data?.revisions?.sections);
    } catch (error) {
      if (error instanceof Refused && error.reason === 'scheduled') setProblem(SCHEDULED);
      else if (error instanceof Refused && error.status === 409) setProblem('As abas foram mudadas em outro lugar. Esta é a versão atual: faça a mudança de novo.');
      else setProblem(`Não salvou: ${error instanceof Refused ? refusalText(error) : errorText(error)}.`);
    } finally {
      // the screen goes back to what the PC has, whatever it answered
      await queryClient.invalidateQueries({ queryKey: ['layout'] });
      setAsked(null);
    }
  };

  return { shown: asked ?? saved, ready: !layout.isPending, busy: asked !== null, problem, save };
}
