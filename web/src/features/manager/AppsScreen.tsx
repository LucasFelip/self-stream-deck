import { AddButton } from './AddButton';
import { AppForm, Picture } from './AppForm';
import type { ManagedApp } from './model';
import { useAppEditor, type ScreenProps } from './useAppEditor';

const tagsOf = (app: ManagedApp): string => [
  app.source === 'custom' ? 'adicionado' : 'da barra de tarefas',
  app.hidden ? 'oculto' : null,
  app.missing ? 'arquivo não encontrado' : null,
].filter(Boolean).join(' · ');

/** The apps of the panel on the PC: add a program, give an app a name and a picture, hide it or remove it. */
export function AppsScreen(props: ScreenProps) {
  const editor = useAppEditor(props);
  const { apps, app, busy, choose } = editor;

  return (
    <section className="editor-page mg-apps">
      <div className="ed-left">
        <AddButton busy={busy} autoFocus />
        <small className="muted mg-hint">Ou arraste programas e atalhos para esta janela.</small>
        <div className="ed-list scroll" aria-label="Apps do painel">
          {apps.map((item) => (
            <button key={item.id} type="button" className={`ed-row mg-row${item.hidden ? ' off' : ''}${item.missing ? ' missing' : ''}`} aria-pressed={item.id === app?.id} data-app-id={item.id} onClick={() => choose(item.id)}>
              <Picture app={item} size="small" />
              <span className="ed-main"><b>{item.name}</b><small className="muted">{tagsOf(item)}</small></span>
            </button>
          ))}
        </div>
      </div>
      <AppForm editor={editor} />
    </section>
  );
}
