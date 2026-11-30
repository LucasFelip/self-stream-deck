import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { Fragment, useEffect, useMemo, useState, useSyncExternalStore, type ReactNode } from 'react';
import { Arranger } from './features/deck/Arranger';
import { CameraOverlay } from './features/camera/CameraOverlay';
import { camera } from './features/camera/controller';
import { EditMode } from './features/editor/EditMode';
import { EditorOverlay } from './features/editor/EditorOverlay';
import { editStore } from './features/editor/editStore';
import { GameWatcher } from './features/game/GameWatcher';
import { AppearanceSheet } from './features/appearance/AppearanceSheet';
import { IdleDimmer } from './features/idle/IdleDimmer';
import { copyPairingCode } from './features/notices/pairing';
import { useNotifications, useUiReload } from './features/notices/useNotices';
import { useAppsRevWatch, useDeckState } from './features/deck/data';
import { AppsPage } from './features/deck/DeckPages';
import { PcPage } from './features/pc/PcPage';
import { PowerPage } from './features/power/PowerPage';
import { SoundPage } from './features/sound/SoundPage';
import { ManagerOverlay } from './features/manager/ManagerOverlay';
import { managerKey } from './features/manager/managerKey';
import { managerStore } from './features/manager/managerStore';
import { PanelEvents } from './features/webhooks/PanelEvents';
import { WindowsPage } from './features/windows/WindowsPage';
import { android } from './lib/android';
import { runBack } from './lib/back';
import { isIOS, vibrate } from './lib/haptics';
import { useConnection, useWakeLock } from './shell/connection';
import { Menu, type MenuItem } from './shell/Menu';
import { Nav } from './shell/Nav';
import { Offline } from './shell/Offline';
import { Pager } from './shell/Pager';
import type { SectionId } from './shell/sections';
import { useSections } from './shell/useSections';
import { SheetsProvider } from './ui/Sheets';
import { ToastProvider, useToast } from './ui/Toast';

// the page of each tab; which of them show, and in what order, is the PC's to say
const PAGES: Record<SectionId, ReactNode> = {
  apps: <AppsPage />,
  windows: <WindowsPage />,
  sound: <SoundPage />,
  pc: <PcPage />,
  power: <PowerPage />,
};

function Shell() {
  const sections = useSections();
  const [menuOpen, setMenuOpen] = useState(false);
  const [idleOpen, setIdleOpen] = useState(false);
  const [lookOpen, setLookOpen] = useState(false);
  const [cameraOpen, setCameraOpen] = useState(false);
  const transmitting = useSyncExternalStore(camera.subscribe, () => camera.getState().sending);
  const toast = useToast();
  const connection = useConnection();
  const state = useDeckState();
  // only the window of the PC is ever handed a key
  const manager = useSyncExternalStore(managerKey.subscribe, managerKey.get) !== null;
  useWakeLock();
  useAppsRevWatch();
  useNotifications();
  useUiReload();

  // the menu entries the features add (the order of the old interface: edit, camera, pairing code on iPhone, dimmer)
  const items: MenuItem[] = [
    ...(manager ? [{ label: 'Apps do PC', onClick: () => managerStore.open() }] : []),
    { label: 'Editar botões', onClick: () => editStore.enter() },
    { label: 'Câmera do celular', onClick: () => setCameraOpen(true) },
    ...(isIOS() && !android() ? [{ label: 'Código de pareamento', onClick: () => void copyPairingCode(toast) }] : []),
    { label: 'Aparência…', onClick: () => setLookOpen(true) },
    { label: 'Escurecer após…', onClick: () => setIdleOpen(true) },
  ];

  // what MainActivity calls (the Android Back button)
  useEffect(() => {
    window.Deck = { back: runBack, vibrate };
    return () => { delete window.Deck; };
  }, []);

  // light haptic tick on every button, like a hardware key
  useEffect(() => {
    const onDown = (event: PointerEvent) => {
      if ((event.target as Element | null)?.closest('button:not(:disabled)')) vibrate(8);
    };
    document.addEventListener('pointerdown', onDown, { capture: true, passive: true });
    return () => document.removeEventListener('pointerdown', onDown, { capture: true });
  }, []);

  return (
    <Pager
      pages={sections?.map((id) => <Fragment key={id}>{PAGES[id]}</Fragment>)}
      nav={(pager) => <Nav sections={sections ?? []} pager={pager} menuOpen={menuOpen} onMenu={() => setMenuOpen((open) => !open)} />}
      aboveMain={<><GameWatcher /><PanelEvents /><Offline connection={connection} /><EditMode /></>}
    >
      <Menu open={menuOpen} onClose={() => setMenuOpen(false)} items={items} />
      <AppearanceSheet open={lookOpen} onClose={() => setLookOpen(false)} />
      <IdleDimmer open={idleOpen} onClose={() => setIdleOpen(false)} blocked={Boolean(state.data?.scheduled) || transmitting} />
      <Arranger />
      <EditorOverlay />
      <ManagerOverlay />
      <CameraOverlay open={cameraOpen} onClose={() => setCameraOpen(false)} />
    </Pager>
  );
}

export function App() {
  const queryClient = useMemo(() => new QueryClient({ defaultOptions: { queries: { refetchOnWindowFocus: false, retry: false } } }), []);
  return (
    <QueryClientProvider client={queryClient}>
      <ToastProvider>
        <SheetsProvider>
          <Shell />
        </SheetsProvider>
      </ToastProvider>
    </QueryClientProvider>
  );
}
