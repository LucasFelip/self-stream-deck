import { SECTIONS, type SectionId } from '../../shell/sections';
import { Icon } from '../../ui/Icon';
import { DEFAULT_TABS, hiddenTabs, moved, sameTabs, toggled } from './tabsModel';
import { useDragOrder } from './useDragOrder';
import { useTabs } from './useTabs';

const tabOf = (id: SectionId) => SECTIONS.find((section) => section.id === id) ?? SECTIONS[0];

/** Which tabs the phone shows and in what order. */
export function TabsScreen() {
  const { shown, ready, busy, problem, save } = useTabs();
  const drag = useDragOrder<SectionId>((id, onto) => {
    if (shown.includes(id) && shown.includes(onto)) void save(moved(shown, id, shown.indexOf(onto)));
  });

  const row = (id: SectionId, index: number | null) => {
    const tab = tabOf(id);
    const on = index !== null;
    const over = drag.dragging?.over === id && drag.dragging.id !== id;
    return (
      <li
        key={id}
        className={`ed-row mg-tab${on ? '' : ' off'}${drag.dragging?.id === id ? ' dragging' : ''}${over ? ' over' : ''}`}
        data-tab={id}
        {...(on ? { 'data-drag': id } : {})}
      >
        <span className="mg-grip" aria-hidden="true">{on ? '⠿' : ''}</span>
        <Icon name={tab.icon} size={20} />
        <span className="ed-main">
          <b>{tab.label}</b>
          <small className="muted">{id === 'apps' ? 'sempre aparece: é onde ficam os botões e o editor' : on ? 'aparece no celular' : 'escondida'}</small>
        </span>
        <span className="ed-arrows" data-no-drag="">
          {on && (
            <>
              <button type="button" className="ed-ico" aria-label={`Subir ${tab.label}`} disabled={busy || index === 0} onClick={() => void save(moved(shown, id, index - 1))}><Icon name="up" size={18} /></button>
              <button type="button" className="ed-ico" aria-label={`Descer ${tab.label}`} disabled={busy || index === shown.length - 1} onClick={() => void save(moved(shown, id, index + 1))}><Icon name="down" size={18} /></button>
            </>
          )}
        </span>
        <button type="button" role="switch" aria-checked={on} aria-label={`Mostrar ${tab.label} no celular`} className="mg-switch" data-no-drag="" disabled={busy || id === 'apps'} onClick={() => void save(toggled(shown, id))}><i aria-hidden="true" /></button>
      </li>
    );
  };

  if (!ready) return <p className="muted ed-hint">Lendo as abas do PC…</p>;
  return (
    <section className="mg-tabs">
      <p className="muted ed-hint">Ligue as abas que você usa e arraste (ou use as setas) para mudar a ordem. O celular muda na hora.</p>
      {problem && <p className="mg-problem" role="alert" id="mg-tabs-problem">{problem}</p>}
      <ul className="mg-tab-list" aria-label="Abas do celular" {...drag.handlers}>
        {shown.map((id, index) => row(id, index))}
        {hiddenTabs(shown).map((id) => row(id, null))}
      </ul>
      <div className="ed-actions">
        <button type="button" id="mg-tabs-default" disabled={busy || sameTabs(shown, DEFAULT_TABS)} onClick={() => void save(DEFAULT_TABS)}>Restaurar padrão</button>
      </div>
    </section>
  );
}
