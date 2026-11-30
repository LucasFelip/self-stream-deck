import { useQuery, useQueryClient } from '@tanstack/react-query';
import { createElement, useCallback, useEffect, useRef, useState } from 'react';
import { errorText } from '../../lib/errors';
import { useToast } from '../../ui/Toast';
import { addApp, applyChange, listApps, removeApp, setHidden } from './api';
import { managerKey } from './managerKey';
import { changesOf, draftOf, fileName, isDirty, Refused, refusalText, type Draft } from './model';
import { toIcon } from './picture';
import { useConfirm } from './useConfirm';

export const why = (error: unknown): string => (error instanceof Refused ? refusalText(error) : errorText(error));

/** What a screen of the manager is given by the overlay. */
export interface ScreenProps {
  /** files chosen or dragged into the window, not added yet */
  incoming: string[] | null;
  onIncomingTaken: () => void;
  /** tells the overlay whether there is work to lose */
  onDirty: (dirty: boolean) => void;
}

/**
 * The apps of the PC and the work on one of them: which is selected, what was typed and not saved, adding, saving, hiding and removing.
 * Both the apps screen and the preview work through it.
 */
export function useAppEditor({ incoming, onIncomingTaken, onDirty }: ScreenProps) {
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

  const app = apps.find((candidate) => candidate.id === selected) ?? apps[0] ?? null;
  const draft = app ? edits ?? draftOf(app) : null;
  const dirty = Boolean(app && edits && isDirty(app, edits));
  const dirtyRef = useRef(dirty);
  dirtyRef.current = dirty;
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

  /** Goes on at once, or after asking when something typed would be lost. */
  const unlessUnsaved = (go: () => void) => {
    if (!dirtyRef.current) { go(); return; }
    confirm({
      title: 'Descartar alterações?', cancel: 'Continuar editando', confirm: 'Descartar',
      body: createElement('p', null, `O que você mudou em ${app?.name ?? 'um app'} ainda não foi salvo.`),
      onConfirm: () => { setEdits(null); setProblem(null); go(); },
    });
  };

  const choose = (id: string) => { if (id !== app?.id) unlessUnsaved(() => open(id)); };

  const change = (part: Partial<Draft>) => {
    if (!app || !draft) return;
    // another app taking its place in the list must not receive what was typed for this one
    setSelected(app.id);
    setEdits({ ...draft, ...part });
    setProblem(null);
  };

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
      body: createElement('p', null, 'O botão sai do celular, com o nome e a imagem que você deu. O programa continua instalado no PC.'),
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
              body: createElement('div', null,
                createElement('p', null, 'Tire o app destas macros antes de removê-lo:'),
                createElement('ul', { className: 'mg-list' }, error.macros.map((name) => createElement('li', { key: name }, name)))),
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

  const undo = () => { setEdits(null); setProblem(null); };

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
        body: createElement('ul', { className: 'mg-list' }, refused.map((line) => createElement('li', { key: line }, line))),
      });
    }
  }, [confirm, open, reload, toast]);

  useEffect(() => {
    if (!incoming) return;
    onIncomingTaken();
    void add(incoming);
  }, [incoming, onIncomingTaken, add]);

  return { list, apps, app, draft, dirty, busy, problem, open, choose, unlessUnsaved, change, save, hide, remove, pickPicture, undo };
}

export type AppEditor = ReturnType<typeof useAppEditor>;
