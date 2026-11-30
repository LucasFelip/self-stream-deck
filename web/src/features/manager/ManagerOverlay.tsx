import { useCallback, useEffect, useRef, useState, useSyncExternalStore } from 'react';
import { Overlay } from '../../ui/Overlay';
import { AppsScreen } from './AppsScreen';
import { onFiles } from './bridge';
import { managerKey } from './managerKey';
import { managerStore } from './managerStore';
import { useConfirm } from './useConfirm';

/** The manager's screen, in the window of the PC only: nothing of it exists where no key was handed over. */
export function ManagerOverlay() {
  const key = useSyncExternalStore(managerKey.subscribe, managerKey.get);
  const open = useSyncExternalStore(managerStore.subscribe, managerStore.isOpen);
  const confirm = useConfirm();
  const [incoming, setIncoming] = useState<string[] | null>(null);
  const dirty = useRef(false);

  const allowed = key !== null;
  // files dragged into the window open the screen, wherever the person was
  useEffect(() => {
    if (!allowed) return undefined;
    return onFiles((paths) => {
      managerStore.open();
      setIncoming((waiting) => [...(waiting ?? []), ...paths]);
    });
  }, [allowed]);

  const close = useCallback(() => {
    if (!dirty.current) { managerStore.close(); return; }
    confirm({
      title: 'Descartar alterações?', cancel: 'Continuar editando', confirm: 'Descartar',
      body: <p>O que você mudou ainda não foi salvo. Se fechar agora, as alterações se perdem.</p>,
      onConfirm: () => { dirty.current = false; managerStore.close(); },
    });
  }, [confirm]);

  const onDirty = useCallback((next: boolean) => { dirty.current = next; }, []);
  const taken = useCallback(() => setIncoming(null), []);

  if (!allowed) return null;
  return (
    <Overlay open={open} title="Apps do PC" onClose={close}>
      {open && <AppsScreen incoming={incoming} onIncomingTaken={taken} onDirty={onDirty} />}
    </Overlay>
  );
}
