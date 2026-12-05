import { useQueryClient } from '@tanstack/react-query';
import { useRef, useState } from 'react';
import { ApiError, call, client } from '../../api/client';
import type { components } from '../../api/schema';
import { errorText } from '../../lib/errors';
import { useToast } from '../../ui/Toast';

type Layout = components['schemas']['Layout'];

/** Saves the order of the keys of Apps, as holding and dragging on the phone does: on the revision on screen, one save at a time. */
export function useKeyOrder() {
  const queryClient = useQueryClient();
  const toast = useToast();
  const saving = useRef<Promise<unknown>>(Promise.resolve());
  const [busy, setBusy] = useState(false);

  const save = (order: string[]) => {
    const revision = queryClient.getQueryData<Layout>(['layout'])?.revisions?.apps;
    setBusy(true);
    queryClient.setQueryData(['layout'], (old: Layout | undefined) => old && { ...old, apps: order });
    saving.current = saving.current
      .then(() => call(client.POST('/api/layout', { body: { page: 'apps', order, revision } })))
      .catch((error: unknown) => {
        toast(error instanceof ApiError && error.status === 409 ? 'A ordem foi mudada em outro painel. Arraste de novo.' : `Não salvou a posição: ${errorText(error)}`, true);
      })
      // what the PC kept, whatever it answered
      .then(() => queryClient.invalidateQueries({ queryKey: ['layout'] }))
      .finally(() => setBusy(false));
  };

  return { save, busy };
}
