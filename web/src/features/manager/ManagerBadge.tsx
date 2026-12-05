import { useQuery } from '@tanstack/react-query';
import { useSyncExternalStore } from 'react';
import { call, client } from '../../api/client';
import { managerKey } from './managerKey';
import { managerStore } from './managerStore';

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
  const label = allowed ? 'Gerenciador conectado com permissão. Abrir os apps do PC' : 'Gerenciador sem permissão: o programa do PC não aceitou a chave';
  return (
    <button type="button" id="manager-status" className={`manager-status${allowed ? '' : ' refused'}`} aria-label={label} title={label} onClick={() => managerStore.open()}>
      <i aria-hidden="true" />
      <span>Gerenciador</span>
      <small>{allowed ? 'conectado' : 'sem acesso'}</small>
    </button>
  );
}
