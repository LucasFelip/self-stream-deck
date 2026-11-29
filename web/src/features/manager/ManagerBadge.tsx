import { useQuery } from '@tanstack/react-query';
import { useSyncExternalStore } from 'react';
import { call, client } from '../../api/client';
import { managerKey } from './managerKey';

const CHECK_MS = 5000;

/** In the manager window only: whether the PC accepts what this window asks as the manager. Nothing at all anywhere else. */
export function ManagerBadge() {
  const key = useSyncExternalStore(managerKey.subscribe, managerKey.get);
  const check = useQuery({
    queryKey: ['manager', 'ping', key],
    queryFn: () => call(client.GET('/api/manager/ping', { headers: { 'X-Manager-Key': key ?? '' } })),
    enabled: key !== null,
    refetchInterval: CHECK_MS,
  });
  if (key === null || check.isPending) return null;
  const allowed = !check.isError;
  const label = allowed ? 'Gerenciador conectado com permissão' : 'Gerenciador sem permissão: o programa do PC não aceitou a chave';
  return (
    <div id="manager-status" className={`manager-status${allowed ? '' : ' refused'}`} role="status" aria-label={label} title={label}>
      <i aria-hidden="true" />
      <span>Gerenciador</span>
      <small>{allowed ? 'conectado' : 'sem acesso'}</small>
    </div>
  );
}
