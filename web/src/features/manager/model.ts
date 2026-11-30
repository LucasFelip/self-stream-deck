/** The manager's apps screen without the screen: what is being edited, what changed, and the words for what the PC refuses. */
import type { components } from '../../api/schema';

export type ManagedApp = components['schemas']['ManagerApp'];

/** What the person is editing of one app, not saved yet. */
export interface Draft {
  name: string;
  args: string;
  cwd: string;
  /** a new picture to send, `'original'` to take the person's one away, or nothing to do */
  picture: Blob | 'original' | null;
}

export const draftOf = (app: ManagedApp): Draft => ({ name: app.name, args: app.args ?? '', cwd: app.cwd ?? '', picture: null });

export function isDirty(app: ManagedApp, draft: Draft): boolean {
  const own = app.source === 'custom';
  return draft.name !== app.name || draft.picture !== null || (own && (draft.args !== (app.args ?? '') || draft.cwd !== (app.cwd ?? '')));
}

/** One request of a save. */
export type Change =
  | { what: 'settings'; args: string; cwd: string }
  | { what: 'name'; name: string }
  | { what: 'original-name' }
  | { what: 'picture'; picture: Blob }
  | { what: 'original-picture' };

/** The requests that turn the app into the draft, in the order they are made. */
export function changesOf(app: ManagedApp, draft: Draft): Change[] {
  const changes: Change[] = [];
  if (app.source === 'custom' && (draft.args !== (app.args ?? '') || draft.cwd !== (app.cwd ?? ''))) changes.push({ what: 'settings', args: draft.args, cwd: draft.cwd });
  const name = draft.name.trim();
  if (name !== app.name) {
    // typing the original name again is the same as giving it back
    if (name === app.originalName) changes.push({ what: 'original-name' });
    else changes.push({ what: 'name', name });
  }
  if (draft.picture === 'original') {
    if (app.ownIcon) changes.push({ what: 'original-picture' });
  } else if (draft.picture) changes.push({ what: 'picture', picture: draft.picture });
  return changes;
}

const REASONS: Record<string, string> = {
  path: 'o caminho do arquivo não é válido',
  extension: 'só é possível adicionar programas (.exe) e atalhos (.lnk)',
  relative: 'o caminho do arquivo está incompleto',
  network: 'arquivos da rede não podem ser adicionados; copie o programa para este PC',
  missing: 'o arquivo não foi encontrado',
  'not-a-file': 'é uma pasta, não um programa',
  name: 'o nome precisa ter de 1 a 40 caracteres',
  args: 'os argumentos passam de 1024 caracteres ou têm mais de uma linha',
  folder: 'a pasta inicial precisa ser uma pasta que existe neste PC',
  limit: 'já há 60 apps adicionados; remova algum antes',
  duplicate: 'este programa já está no painel com esses mesmos argumentos',
  taskbar: 'um app da barra de tarefas só pode ser ocultado',
  'in-use': 'o app é usado em macros',
  icon: 'a imagem não pôde ser usada',
};

/** What the PC answered when it refused something. */
export class Refused extends Error {
  readonly status: number;
  readonly reason: string | null;
  readonly macros: readonly string[];

  constructor(status: number, reason: string | null, macros: readonly string[], message: string) {
    super(message);
    this.name = 'Refused';
    this.status = status;
    this.reason = reason;
    this.macros = macros;
  }
}

/** A refusal in the person's words. */
export function refusalText(error: Refused): string {
  if (error.reason && REASONS[error.reason]) return REASONS[error.reason] ?? error.message;
  if (error.status === 401) return 'o programa do PC não aceitou a permissão desta janela; espere alguns segundos e tente de novo';
  if (error.status === 404) return 'este app não está mais no painel';
  if (error.status === 413) return 'o envio é grande demais para o PC';
  if (error.status === 429) return 'muitas tentativas; aguarde um minuto';
  return `o PC recusou (${error.message})`;
}

/** "C:\Tools\a.exe" -> "a.exe" */
export const fileName = (path: string): string => path.split(/[\\/]/).filter(Boolean).pop() ?? path;
