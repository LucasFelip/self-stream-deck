import { useEffect, useRef, useState, useSyncExternalStore, type CSSProperties } from 'react';
import { Icon } from '../../ui/Icon';
import { useToast } from '../../ui/Toast';
import { camera } from '../camera/controller';
import { editStore, useEditing } from '../editor/editStore';
import { arrangeStore, slotId, useIsLifted, useIsTarget } from './arrangeStore';
import { keycapText, type DeckItem } from './items';
import { useTint } from './tint';

function Fallback({ name }: { name: string }) {
  return <div className="fallback">{name.charAt(0).toUpperCase()}</div>;
}

function Visual({ item }: { item: DeckItem }) {
  const [broken, setBroken] = useState(false);
  if (item.kind === 'app') {
    if (!item.hasIcon || broken) return <Fallback name={item.label} />;
    // a long press on an icon must not start the browser image drag
    return <img src={`/api/icon/${item.id}?v=${item.iconVersion || ''}`} alt="" draggable={false} onError={() => setBroken(true)} />;
  }
  if (item.kind === 'shortcut') return <div className="keycap">{keycapText(item.display)}</div>;
  if (item.kind === 'camera') return <div className="fallback cam"><Icon name="camera" size={30} /></div>;
  return (
    <div className="keycap macro">
      <Icon name="play" size={22} />
      <small>{`${item.steps} passo${item.steps === 1 ? '' : 's'}`}</small>
    </div>
  );
}

interface TileProps {
  item: DeckItem;
  running: boolean;
  open: boolean;
  /** what a tap does; a macro can take seconds, so the key stays marked busy until it ends */
  onTap: (item: DeckItem) => Promise<void> | void;
}

/** A key: icon (or key combination) over its name. Marks that its app is running or has a window, and that it was just pressed. */
export function Tile({ item, running, open, onTap }: TileProps) {
  const lifting = useIsLifted(item.key);
  const target = useIsTarget(item.key);
  const [launched, setLaunched] = useState(false);
  const [busy, setBusy] = useState(false);
  const timer = useRef<ReturnType<typeof setTimeout> | undefined>(undefined);
  useEffect(() => () => clearTimeout(timer.current), []);

  const editing = useEditing();
  const toast = useToast();
  // a red dot on the camera key means it is transmitting
  const live = useSyncExternalStore(camera.subscribe, () => item.kind === 'camera' && camera.getState().sending);
  const press = () => {
    if (arrangeStore.justDropped) return; // the touch that ended a drag is not a tap
    if (editing) { // edit mode: a tap edits the key, it never launches it
      if (item.kind === 'camera') toast('A tecla da câmera não tem o que editar');
      else editStore.openEditor({ key: item.key });
      return;
    }
    setLaunched(true);
    clearTimeout(timer.current);
    timer.current = setTimeout(() => setLaunched(false), 250);
    const result = onTap(item);
    if (result && typeof result.then === 'function') {
      setBusy(true);
      void result.finally(() => setBusy(false));
    }
  };

  // the tone of the key: from its icon (an app) or from its name (a shortcut); a macro and the camera keep the plain look
  const icon = item.kind === 'app' && item.hasIcon ? `/api/icon/${item.id}?v=${item.iconVersion || ''}` : null;
  const tint = useTint(icon, item.kind === 'app' || item.kind === 'shortcut' ? item.label : null);
  const className = ['tile', tint && 'tinted', live && 'live', running && 'running', open && 'open', launched && 'launched', busy && 'busy', lifting && 'lifting', target && 'drop-target'].filter(Boolean).join(' ');
  return (
    <button type="button" className={className} style={tint ? ({ '--tint': tint } as CSSProperties) : undefined} data-key={item.key} data-app-id={item.kind === 'app' || item.kind === 'camera' ? item.id : undefined} aria-label={item.kind === 'app' || item.kind === 'camera' ? item.label : undefined} onClick={press}>
      {/* another picture of the same app starts over: the one before may have failed to load */}
      <Visual key={item.kind === 'app' ? item.iconVersion : item.kind} item={item} />
      <span>{item.label}</span>
    </button>
  );
}

/** An empty cell of the grid: keeps the page's grid whole, and takes a key dropped on it to the end. */
export function Slot({ section, index }: { section: 'apps'; index: number }) {
  const target = useIsTarget(slotId(section, index));
  const editing = useEditing();
  const create = () => { if (editing && !arrangeStore.justDropped) editStore.openEditor({ create: section }); };
  // while editing an empty slot is a "+" button (the "+" itself is drawn by CSS)
  const buttonProps = editing ? { role: 'button', tabIndex: 0, 'aria-label': 'Adicionar botão' } : {};
  return (
    <div
      className={`slot${target ? ' drop-target' : ''}`}
      data-slot={slotId(section, index)}
      {...buttonProps}
      onClick={create}
      onKeyDown={(event) => { if (event.key === 'Enter' || event.key === ' ') { event.preventDefault(); create(); } }}
    />
  );
}
