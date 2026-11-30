/** The manager's requests. Each one carries the key of the moment: a restarted PC program has handed over a new one. */
import { call, client } from '../../api/client';
import { managerKey } from './managerKey';
import type { SectionId } from '../../shell/sections';
import { Refused, type Change, type ManagedApp } from './model';

const headers = () => ({ 'X-Manager-Key': managerKey.get() ?? '' });

async function answer<T>(request: Promise<{ data?: T; error?: unknown; response: Response }>): Promise<T> {
  const { data, error, response } = await request;
  if (response.ok) return data as T;
  const body = (error ?? {}) as { error?: unknown; reason?: unknown; macros?: unknown };
  throw new Refused(
    response.status,
    typeof body.reason === 'string' ? body.reason : null,
    Array.isArray(body.macros) ? body.macros.filter((name): name is string => typeof name === 'string') : [],
    typeof body.error === 'string' ? body.error : `HTTP ${response.status}`,
  );
}

export const listApps = async (): Promise<ManagedApp[]> => (await answer(client.GET('/api/manager/apps', { headers: headers() }))).apps;

export const addApp = async (path: string): Promise<string> => (await answer(client.POST('/api/manager/apps', { body: { path }, headers: headers() }))).id;

export const removeApp = async (id: string): Promise<void> => {
  await answer(client.DELETE('/api/manager/apps/{id}', { params: { path: { id } }, headers: headers() }));
};

export async function applyChange(id: string, change: Change): Promise<void> {
  const params = { path: { id } };
  switch (change.what) {
    case 'settings':
      await answer(client.POST('/api/manager/apps/{id}', { params, body: { args: change.args, cwd: change.cwd }, headers: headers() }));
      break;
    case 'name':
      await answer(client.POST('/api/manager/apps/{id}/name', { params, body: { name: change.name }, headers: headers() }));
      break;
    case 'original-name':
      await answer(client.DELETE('/api/manager/apps/{id}/name', { params, headers: headers() }));
      break;
    case 'picture':
      await answer(client.POST('/api/manager/apps/{id}/icon', {
        params,
        // the picture goes as it is, not as JSON
        body: change.picture as unknown as string,
        bodySerializer: (body) => body as unknown as BodyInit,
        headers: { ...headers(), 'Content-Type': 'image/png' },
      }));
      break;
    case 'original-picture':
      await answer(client.DELETE('/api/manager/apps/{id}/icon', { params, headers: headers() }));
      break;
  }
}

export const saveSections = async (sections: SectionId[], revision: number | undefined): Promise<void> => {
  await answer(client.POST('/api/manager/sections', { body: { sections, revision }, headers: headers() }));
};

/** Hiding is the same list the phone's editor keeps, saved on the revision just read. */
export async function setHidden(id: string, hidden: boolean): Promise<void> {
  const editor = await call(client.GET('/api/editor'));
  const others = editor.apps.filter((app) => app.hidden && app.id !== id).map((app) => app.id);
  await call(client.POST('/api/editor/apps', { body: { hidden: hidden ? [...others, id] : others, revision: editor.revisions?.apps } }));
}
