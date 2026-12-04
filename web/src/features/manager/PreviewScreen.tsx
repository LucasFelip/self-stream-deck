import { useEffect, useLayoutEffect, useRef, useState, type CSSProperties } from 'react';
import { SECTIONS, type SectionId } from '../../shell/sections';
import { Icon } from '../../ui/Icon';
import { useDeckData } from '../deck/data';
import { editStore } from '../editor/editStore';
import type { DeckItem } from '../deck/items';
import { END, reorder } from '../deck/layout';
import { useTint } from '../deck/tint';
import { AddButton } from './AddButton';
import { AppForm } from './AppForm';
import { managerStore } from './managerStore';
import { BAR_H, previewLayout, RAIL_W, SCREENS, STRIP_H, type Orientation } from './previewModel';
import { moved, toggled } from './tabsModel';
import { useAppEditor, type ScreenProps } from './useAppEditor';
import { useDragOrder } from './useDragOrder';
import { useKeyOrder } from './useKeyOrder';
import { useTabs } from './useTabs';

type Picked = { kind: 'app' } | { kind: 'macro'; key: string; label: string } | { kind: 'camera' } | { kind: 'tab'; id: SectionId };

const tabOf = (id: SectionId) => SECTIONS.find((section) => section.id === id) ?? SECTIONS[0];

/** A key as the phone draws it. Choosing it never does what a tap on the phone does: it shows its properties. */
function Key({ item, selected, over, onPick }: { item: DeckItem; selected: boolean; over: boolean; onPick: () => void }) {
  const icon = item.kind === 'app' && item.hasIcon ? `/api/icon/${item.id}?v=${item.iconVersion || ''}` : null;
  const tint = useTint(icon, item.kind === 'app' ? item.label : null);
  const [broken, setBroken] = useState<string | null>(null);
  return (
    <button
      type="button"
      className={`tile mg-key${tint ? ' tinted' : ''}${selected ? ' selected' : ''}${over ? ' drop-target' : ''}`}
      style={tint ? ({ '--tint': tint } as CSSProperties) : undefined}
      data-preview-key={item.key}
      data-drag={item.key}
      aria-label={item.label}
      aria-pressed={selected}
      onClick={onPick}
    >
      {item.kind === 'app' && icon && broken !== icon ? <img src={icon} alt="" draggable={false} onError={() => setBroken(icon)} />
        : item.kind === 'macro' ? <div className="keycap macro"><Icon name="play" size={22} /></div>
          : <div className="fallback">{item.kind === 'camera' ? <Icon name="camera" size={30} /> : item.label.charAt(0).toUpperCase()}</div>}
      {item.kind !== 'app' && item.kind !== 'camera' && <span>{item.label}</span>}
    </button>
  );
}

/** The largest scale (never above 1) at which the phone fits the room there is. */
function useFit(width: number, height: number) {
  const room = useRef<HTMLDivElement | null>(null);
  const [scale, setScale] = useState(0.5);
  useLayoutEffect(() => {
    const element = room.current;
    if (!element) return undefined;
    const measure = () => setScale(Math.max(0.1, Math.min(1, element.clientWidth / width, element.clientHeight / height)));
    measure();
    const observer = new ResizeObserver(measure);
    observer.observe(element);
    return () => observer.disconnect();
  }, [width, height]);
  return { room, scale };
}

/** The manager's main screen: the phone as it is now, where keys and tabs are dragged, and the properties of what is selected beside it. */
export function PreviewScreen(props: ScreenProps) {
  const editor = useAppEditor(props);
  const tabs = useTabs();
  const order = useKeyOrder();
  const { ready, apps: keys } = useDeckData();
  const [orientation, setOrientation] = useState<Orientation>('landscape');
  const [picked, setPicked] = useState<Picked>({ kind: 'app' });
  // an app just added is what the person is looking at
  const added = editor.apps.length;
  const before = useRef(added);
  useEffect(() => {
    if (added > before.current && before.current > 0) setPicked({ kind: 'app' });
    before.current = added;
  }, [added]);

  const screen = SCREENS[orientation];
  const { room, scale } = useFit(screen.width, screen.height);
  const { base, fit } = previewLayout(keys.length, orientation);
  const cells = fit.cols * fit.rows;

  const keyDrag = useDragOrder<string>((lifted, onto) => {
    const now = keys.map((item) => item.key);
    const next = reorder(now, lifted, onto.startsWith('slot') ? END : onto);
    if (next.some((key, index) => key !== now[index])) order.save(next);
  });
  const tabDrag = useDragOrder<SectionId>((id, onto) => { void tabs.save(moved(tabs.shown, id, tabs.shown.indexOf(onto))); });

  const pick = (item: DeckItem) => {
    if (item.kind === 'app') {
      if (item.id === editor.app?.id) setPicked({ kind: 'app' });
      else editor.unlessUnsaved(() => { editor.open(item.id); setPicked({ kind: 'app' }); });
    } else {
      editor.unlessUnsaved(() => setPicked(item.kind === 'macro' ? { kind: 'macro', key: item.key, label: item.label } : { kind: 'camera' }));
    }
  };

  const selectedKey = picked.kind === 'app' ? `a:${editor.app?.id ?? ''}` : picked.kind === 'macro' ? picked.key : picked.kind === 'camera' ? 'c:camera' : '';
  const keysStyle = { '--cols': fit.cols, '--rows': fit.rows, '--icon': `${fit.icon}px`, '--apps-icon': `${fit.icon}px`, '--tile-h': `${base.tileH}px` } as CSSProperties;

  const properties = () => {
    if (picked.kind === 'tab') {
      const tab = tabOf(picked.id);
      return (
        <div className="card ed-form">
          <h3>Aba {tab.label}</h3>
          <p className="muted ed-hint">Arraste a aba na prévia para mudar a ordem.{picked.id === 'apps' ? ' Apps sempre aparece: é onde ficam os botões e o editor.' : ''}</p>
          {tabs.problem && <p className="mg-problem" role="alert">{tabs.problem}</p>}
          {picked.id !== 'apps' && (
            <div className="ed-actions">
              <button type="button" id="mg-tab-toggle" disabled={tabs.busy} onClick={() => void tabs.save(toggled(tabs.shown, picked.id))}>{tabs.shown.includes(picked.id) ? 'Ocultar do celular' : 'Mostrar no celular'}</button>
            </div>
          )}
        </div>
      );
    }
    if (picked.kind === 'macro') {
      return (
        <div className="card ed-form">
          <h3>{picked.label}</h3>
          <p className="muted ed-hint">Uma macro. Os passos dela são mudados no editor de botões.</p>
          <div className="ed-actions"><button type="button" id="mg-edit-macro" onClick={() => { managerStore.close(); editStore.openEditor({ key: picked.key }); }}>Editar a macro</button></div>
        </div>
      );
    }
    if (picked.kind === 'camera') {
      return <div className="card ed-form"><h3>Câmera</h3><p className="muted ed-hint">A tecla da câmera do celular não tem o que mudar; você pode mudá-la de lugar.</p></div>;
    }
    return <AppForm editor={editor} />;
  };

  return (
    <section className="editor-page mg-preview">
      <div className="ed-left">
        <div className="mg-preview-bar">
          <div className="ed-tabs">
            {(['landscape', 'portrait'] as const).map((way) => <button key={way} type="button" className="chip big-chip" data-orientation={way} aria-pressed={way === orientation} onClick={() => setOrientation(way)}>{way === 'landscape' ? 'Deitado' : 'Em pé'}</button>)}
          </div>
          <AddButton busy={editor.busy} />
        </div>
        <small className="muted mg-hint">Arraste botões e abas para mudar a ordem, ou programas do Explorador para a janela. Clicar aqui não abre nada no PC.</small>
        {tabs.problem && picked.kind !== 'tab' && <p className="mg-problem" role="alert">{tabs.problem}</p>}
        <div className="mg-room" ref={room}>
          <div className="mg-sizer" style={{ width: screen.width * scale, height: screen.height * scale }}>
            <div className={`mg-phone ${orientation}`} style={{ width: screen.width, height: screen.height, transform: `scale(${scale})`, '--mg-rail': `${RAIL_W}px`, '--mg-bar': `${BAR_H}px`, '--mg-strip': `${STRIP_H}px` } as CSSProperties}>
              <div className="mg-phone-tabs" aria-label="Abas na prévia" {...tabDrag.handlers}>
                {tabs.shown.map((id) => (
                  <button key={id} type="button" className={`tab${tabDrag.dragging?.over === id ? ' over' : ''}`} data-preview-tab={id} data-drag={id} aria-selected={id === 'apps'} aria-pressed={picked.kind === 'tab' && picked.id === id} onClick={() => editor.unlessUnsaved(() => setPicked({ kind: 'tab', id }))}>
                    <Icon name={tabOf(id).icon} />
                    <span className="tab-label">{tabOf(id).label}</span>
                  </button>
                ))}
              </div>
              <div className={`mg-phone-page${fit.mode === 'scroll' ? ' scroll' : ''}`} style={keysStyle}>
                {ready && (
                  <div className={`grid${fit.mode === 'fit' ? ' compact' : ''}`} {...keyDrag.handlers}>
                    {keys.map((item) => <Key key={item.key} item={item} selected={item.key === selectedKey} over={keyDrag.dragging?.over === item.key} onPick={() => pick(item)} />)}
                    {Array.from({ length: Math.max(0, cells - keys.length) }, (_, i) => <div key={`slot${i}`} className={`slot${keyDrag.dragging?.over === `slot${i}` ? ' drop-target' : ''}`} data-drag={`slot${i}`} />)}
                  </div>
                )}
              </div>
            </div>
          </div>
        </div>
      </div>
      {properties()}
    </section>
  );
}
