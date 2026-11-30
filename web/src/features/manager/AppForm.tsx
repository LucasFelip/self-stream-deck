import { useEffect, useMemo, useRef, useState } from 'react';
import type { Draft, ManagedApp } from './model';
import { ACCEPT } from './picture';
import { why, type AppEditor } from './useAppEditor';

const iconOf = (app: ManagedApp): string => `/api/icon/${app.id}?v=${app.iconVersion}`;

export function Picture({ app, draft, size }: { app: ManagedApp; draft?: Draft; size: 'small' | 'large' }) {
  const chosen = draft?.picture instanceof Blob ? draft.picture : null;
  const preview = useMemo(() => (chosen ? URL.createObjectURL(chosen) : null), [chosen]);
  useEffect(() => () => { if (preview) URL.revokeObjectURL(preview); }, [preview]);
  const [broken, setBroken] = useState<string | null>(null);
  const source = preview ?? (app.hasIcon ? iconOf(app) : null);
  const className = size === 'small' ? 'ed-appicon' : 'mg-picture';
  if (!source || broken === source) return <span className={className}><b>{app.name.charAt(0).toUpperCase()}</b></span>;
  return <span className={className}><img src={source} alt={size === 'large' ? `Imagem de ${app.name}` : ''} draggable={false} onError={() => setBroken(source)} /></span>;
}

/** The properties of the selected app: name, picture, file settings, hide and remove. */
export function AppForm({ editor }: { editor: AppEditor }) {
  const { list, app, draft, dirty, busy, problem, change, save, hide, remove, pickPicture, undo } = editor;
  const file = useRef<HTMLInputElement | null>(null);
  return (
    <div className="card ed-form">
      {list.isError && <p className="mg-problem" role="alert">Não foi possível ler os apps do PC: {why(list.error)}. <button type="button" className="mg-link" onClick={() => void list.refetch()}>Tentar de novo</button></p>}
      {!app && problem && <p className="mg-problem" role="alert" id="mg-problem">{problem}</p>}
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
            {dirty && <button type="button" id="mg-undo" disabled={busy} onClick={undo}>Desfazer</button>}
            <button type="submit" id="mg-save" className="ed-save" data-dirty={String(dirty)} disabled={busy || !dirty || !draft.name.trim()}>{busy ? 'Aguarde…' : 'Salvar'}</button>
          </div>
        </form>
      )}
    </div>
  );
}
