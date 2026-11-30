import { useQuery, useQueryClient } from '@tanstack/react-query';
import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { errorText } from '../../lib/errors';
import { Icon } from '../../ui/Icon';
import { useToast } from '../../ui/Toast';
import { addApp, applyChange, listApps, removeApp, setHidden } from './api';
import { canChooseFiles, chooseFiles } from './bridge';
import { managerKey } from './managerKey';
import { changesOf, draftOf, fileName, isDirty, Refused, refusalText, type Draft, type ManagedApp } from './model';
import { ACCEPT, toIcon } from './picture';
import { useConfirm } from './useConfirm';

const why = (error: unknown): string => (error instanceof Refused ? refusalText(error) : errorText(error));
const iconOf = (app: ManagedApp): string => `/api/icon/${app.id}?v=${app.iconVersion}`;

function Picture({ app, draft, size }: { app: ManagedApp; draft?: Draft; size: 'small' | 'large' }) {
  const chosen = draft?.picture instanceof Blob ? draft.picture : null;
  const preview = useMemo(() => (chosen ? URL.createObjectURL(chosen) : null), [chosen]);
  useEffect(() => () => { if (preview) URL.revokeObjectURL(preview); }, [preview]);
  const [broken, setBroken] = useState<string | null>(null);
  const source = preview ?? (app.hasIcon ? iconOf(app) : null);
  const className = size === 'small' ? 'ed-appicon' : 'mg-picture';
  if (!source || broken === source) return <span className={className}><b>{app.name.charAt(0).toUpperCase()}</b></span>;
  return <span className={className}><img src={source} alt={size === 'large' ? `Imagem de ${app.name}` : ''} onError={() => setBroken(source)} /></span>;
}

const tagsOf = (app: ManagedApp): string => [
  app.source === 'custom' ? 'adicionado' : 'da barra de tarefas',
  app.hidden ? 'oculto' : null,
  app.missing ? 'arquivo não encontrado' : null,
].filter(Boolean).join(' · ');

interface AppsScreenProps {
  /** files chosen or dragged into the window, not added yet */
  incoming: string[] | null;
  onIncomingTaken: () => void;
  /** tells the overlay whether there is work to lose */
  onDirty: (dirty: boolean) => void;
}

/** The apps of the panel on the PC: add a program, give an app a name and a picture, hide it or remove it. */
export function AppsScreen({ incoming, onIncomingTaken, onDirty }: AppsScreenProps) {
  const toast = useToast();
  const confirm = useConfirm();
  const queryClient = useQueryClient();
  const list = useQuery({ queryKey: ['manager', 'apps'], queryFn: listApps, retry: false, enabled: managerKey.get() !== null });
  const apps = list.data ?? [];

  const [selected, setSelected] = useState<string | null>(null);
  // the edits of the selected app; null: nothing typed, the form shows what the PC has
  const [edits, setEdits] = useState<Draft | null>(null);
  const [busy, setBusy] = useState(false);
  const [problem, setProblem] = useState<string | null>(null);
  const file = useRef<HTMLInputElement | null>(null);

  const app = apps.find((candidate) => candidate.id === selected) ?? apps[0] ?? null;
  const draft = app ? edits ?? draftOf(app) : null;
  const dirty = Boolean(app && edits && isDirty(app, edits));
  useEffect(() => { onDirty(dirty); }, [dirty, onDirty]);

  const reload = useCallback(async () => {
    await queryClient.invalidateQueries({ queryKey: ['manager', 'apps'] });
    for (const key of ['apps', 'layout', 'macros']) void queryClient.invalidateQueries({ queryKey: [key] });
  }, [queryClient]);

  const open = useCallback((id: string) => {
    setSelected(id);
    setEdits(null);
    setProblem(null);
  }, []);

  // the app being edited was removed somewhere else: what was typed belongs to it, not to whichever takes its place
  const gone = Boolean(edits && list.data && !list.data.some((candidate) => candidate.id === selected));
  useEffect(() => {
    if (!gone) return;
    setEdits(null);
    setSelected(null);
    setProblem('O app que você estava editando saiu do painel.');
  }, [gone]);

  const choose = (id: string) => {
    if (id === app?.id) return;
    if (!dirty) { open(id); return; }
    confirm({
      title: 'Descartar alterações?', cancel: 'Continuar editando', confirm: 'Descartar',
      body: <p>O que você mudou em {app?.name} ainda não foi salvo.</p>,
      onConfirm: () => open(id),
    });
  };

  const change = (part: Partial<Draft>) => {
    if (!app || !draft) return;
    // another app taking its place in the list must not receive what was typed for this one
    setSelected(app.id);
    setEdits({ ...draft, ...part });
    setProblem(null);
  };

  /** Adds each file; the ones the PC refuses are listed with the reason. */
  const add = useCallback(async (paths: string[]) => {
    setBusy(true);
    const refused: string[] = [];
    let last: string | null = null;
    let added = 0;
    for (const path of paths) {
      try {
        last = await addApp(path);
        added += 1;
      } catch (error) {
        refused.push(`${fileName(path)}: ${why(error)}`);
      }
    }
    await reload();
    setBusy(false);
    // what was being typed stays on screen; the new app is selected when nothing was
    if (last && !dirtyRef.current) open(last);
    if (added) toast(added === 1 ? 'App adicionado' : `${added} apps adicionados`);
    if (refused.length) {
      confirm({
        title: refused.length === 1 ? 'Um arquivo não foi adicionado' : `${refused.length} arquivos não foram adicionados`,
        cancel: 'Entendi',
        body: <ul className="mg-list">{refused.map((line) => <li key={line}>{line}</li>)}</ul>,
      });
    }
  }, [confirm, open, reload, toast]);

  const dirtyRef = useRef(dirty);
  dirtyRef.current = dirty;
  useEffect(() => {
    if (!incoming) return;
    onIncomingTaken();
    void add(incoming);
  }, [incoming, onIncomingTaken, add]);

  const save = async () => {
    if (!app || !draft) return;
    setBusy(true);
    setProblem(null);
    try {
      for (const step of changesOf(app, draft)) await applyChange(app.id, step);
      await reload();
      setEdits(null);
      toast('Salvo');
    } catch (error) {
      // what was typed stays; what the PC already took shows as saved after the reload
      await reload();
      setProblem(`Não salvou: ${why(error)}.`);
    } finally {
      setBusy(false);
    }
  };

  const hide = async () => {
    if (!app) return;
    setBusy(true);
    setProblem(null);
    try {
      await setHidden(app.id, !app.hidden);
      await reload();
      toast(app.hidden ? 'O botão voltou ao celular' : 'O botão saiu do celular');
    } catch (error) {
      setProblem(`Não foi possível ${app.hidden ? 'mostrar' : 'ocultar'}: ${why(error)}.`);
    } finally {
      setBusy(false);
    }
  };

  const remove = () => {
    if (!app) return;
    const target = app;
    confirm({
      title: `Remover ${target.name}?`, cancel: 'Manter', confirm: 'Remover', danger: true,
      body: <p>O botão sai do celular, com o nome e a imagem que você deu. O programa continua instalado no PC.</p>,
      onConfirm: () => {
        setBusy(true);
        setProblem(null);
        removeApp(target.id).then(async () => {
          setEdits(null);
          setSelected(null);
          await reload();
          toast('App removido');
        }).catch((error: unknown) => {
          if (error instanceof Refused && error.reason === 'in-use') {
            confirm({
              title: 'O app é usado em macros', cancel: 'Entendi',
              body: <><p>Tire o app destas macros antes de removê-lo:</p><ul className="mg-list">{error.macros.map((name) => <li key={name}>{name}</li>)}</ul></>,
            });
          } else setProblem(`Não foi possível remover: ${why(error)}.`);
        }).finally(() => setBusy(false));
      },
    });
  };

  const pickPicture = async (chosen: File | undefined) => {
    if (!chosen) return;
    try {
      change({ picture: await toIcon(chosen) });
    } catch (error) {
      setProblem(error instanceof Error ? error.message : String(error));
    }
  };

  return (
    <section className="editor-page mg-apps">
      <div className="ed-left">
        <button type="button" id="mg-add" className="ed-add" autoFocus disabled={busy || !canChooseFiles()} onClick={chooseFiles}>
          <Icon name="plus" size={18} />
          <span>Adicionar app</span>
        </button>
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
      <div className="card ed-form">
        {list.isError && <p className="mg-problem" role="alert">Não foi possível ler os apps do PC: {why(list.error)}. <button type="button" className="mg-link" onClick={() => void list.refetch()}>Tentar de novo</button></p>}
        {!app && !list.isError && <p className="muted ed-hint">{list.isPending ? 'Lendo os apps do PC…' : 'Nenhum app no painel ainda. Toque em “Adicionar app”.'}</p>}
        {app && draft && (
          <form className="mg-form" onSubmit={(event) => { event.preventDefault(); if (dirty && !busy && draft.name.trim()) void save(); }}>
            {app.missing && <p className="mg-problem" role="alert">O arquivo deste app não está mais no PC. Recoloque-o no mesmo lugar ou remova o app.</p>}
            <label className="ed-field">
              <span>Nome</span>
              <input id="mg-name" className="ed-input" type="text" maxLength={40} value={draft.name} autoComplete="off" spellCheck={false} onChange={(event) => change({ name: event.target.value })} />
            </label>
            {draft.name.trim() !== app.originalName && (
              <button type="button" className="mg-link" id="mg-original-name" onClick={() => change({ name: app.originalName })}>Usar o nome original ({app.originalName})</button>
            )}
            <div className="ed-field">
              <span>Imagem</span>
              <div className="mg-picture-row">
                {draft.picture === 'original' ? <span className="mg-picture"><small className="muted">original</small></span> : <Picture app={app} draft={draft} size="large" />}
                <div className="mg-picture-actions">
                  <button type="button" className="chip big-chip" id="mg-choose-picture" onClick={() => file.current?.click()}>Escolher imagem…</button>
                  {(app.ownIcon || draft.picture instanceof Blob) && (
                    <button type="button" className="chip big-chip" id="mg-original-picture" onClick={() => change({ picture: app.ownIcon ? 'original' : null })}>Restaurar imagem original</button>
                  )}
                </div>
                <input ref={file} id="mg-file" type="file" accept={ACCEPT} hidden onChange={(event) => { void pickPicture(event.target.files?.[0]); event.target.value = ''; }} />
              </div>
            </div>
            {app.source === 'custom' && (
              <>
                <label className="ed-field"><span>Arquivo</span><input className="ed-input mg-readonly" type="text" readOnly value={app.path ?? ''} /></label>
                <label className="ed-field"><span>Argumentos</span><input id="mg-args" className="ed-input" type="text" maxLength={1024} value={draft.args} placeholder="opcional" autoComplete="off" spellCheck={false} onChange={(event) => change({ args: event.target.value })} /></label>
                <label className="ed-field"><span>Pasta inicial</span><input id="mg-cwd" className="ed-input" type="text" maxLength={259} value={draft.cwd} placeholder="a do programa" autoComplete="off" spellCheck={false} onChange={(event) => change({ cwd: event.target.value })} /></label>
              </>
            )}
            {problem && <p className="mg-problem" role="alert" id="mg-problem">{problem}</p>}
            <div className="ed-actions">
              <button type="button" id="mg-hide" disabled={busy} onClick={() => void hide()}>{app.hidden ? 'Mostrar no celular' : 'Ocultar do celular'}</button>
              {app.source === 'custom' && <button type="button" id="mg-remove" className="ed-delete" disabled={busy} onClick={remove}>Remover</button>}
              {dirty && <button type="button" id="mg-undo" disabled={busy} onClick={() => { setEdits(null); setProblem(null); }}>Desfazer</button>}
              <button type="submit" id="mg-save" className="ed-save" data-dirty={String(dirty)} disabled={busy || !dirty || !draft.name.trim()}>{busy ? 'Aguarde…' : 'Salvar'}</button>
            </div>
          </form>
        )}
      </div>
    </section>
  );
}
