import { useCallback, useEffect, useRef, useState, useSyncExternalStore } from 'react';
import { Overlay } from '../../ui/Overlay';
import { AppsScreen } from './AppsScreen';
import { onFiles } from './bridge';
import { PreviewScreen } from './PreviewScreen';
import { TabsScreen } from './TabsScreen';
import { managerKey } from './managerKey';
import { managerStore } from './managerStore';
import { useConfirm } from './useConfirm';

type Screen = 'preview' | 'apps' | 'tabs';
const SCREENS: ReadonlyArray<readonly [Screen, string]> = [['preview', 'Painel'], ['apps', 'Apps'], ['tabs', 'Abas']];

/** The manager's screen, in the window of the PC only: nothing of it exists where no key was handed over. */
export function ManagerOverlay() {
  const key = useSyncExternalStore(managerKey.subscribe, managerKey.get);
  const open = useSyncExternalStore(managerStore.subscribe, managerStore.isOpen);
  const confirm = useConfirm();
  const [incoming, setIncoming] = useState<string[] | null>(null);
  const dirty = useRef(false);
  const [screen, setScreen] = useState<Screen>('preview');

  const allowed = key !== null;
  // files dragged into the window open the screen, wherever the person was
  useEffect(() => {
    if (!allowed) return undefined;
    return onFiles((paths) => {
      // dropped on the deck: the list shows what came in; on the tabs, which have no apps, too
      const closed = !managerStore.isOpen();
      setScreen((now) => (closed || now === 'tabs' ? 'apps' : now));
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

  const show = (next: Screen) => {
    if (next === screen) return;
    if (!dirty.current) { setScreen(next); return; }
    confirm({
      title: 'Descartar alterações?', cancel: 'Continuar editando', confirm: 'Descartar',
      body: <p>O que você mudou no app ainda não foi salvo.</p>,
      onConfirm: () => { dirty.current = false; setScreen(next); },
    });
  };

  const onDirty = useCallback((next: boolean) => { dirty.current = next; }, []);
  const taken = useCallback(() => setIncoming(null), []);

  if (!allowed) return null;
  return (
    <Overlay open={open} title="Gerenciador do PC" onClose={close}>
      {open && (
        <div className="mg-screens">
          <div className="ed-tabs">
            {SCREENS.map(([id, text]) => <button key={id} type="button" className="chip big-chip" data-screen={id} aria-pressed={id === screen} onClick={() => show(id)}>{text}</button>)}
          </div>
          {screen === 'preview' && <PreviewScreen incoming={incoming} onIncomingTaken={taken} onDirty={onDirty} />}
          {screen === 'apps' && <AppsScreen incoming={incoming} onIncomingTaken={taken} onDirty={onDirty} />}
          {screen === 'tabs' && <TabsScreen />}
        </div>
      )}
    </Overlay>
  );
}
