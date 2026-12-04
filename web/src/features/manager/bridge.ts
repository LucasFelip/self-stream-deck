/**
 * What only the window of the PC can do for this page: open the Windows file chooser, and tell which files were dragged into it. The
 * window answers with the `ssd-manager-files` event, carrying the complete paths.
 */
declare global {
  interface Window { ipc?: { postMessage: (message: string) => void } }
}

export const FILES_EVENT = 'ssd-manager-files';

export const canChooseFiles = (): boolean => typeof window.ipc?.postMessage === 'function';

export const chooseFiles = (): void => window.ipc?.postMessage('pick-programs');

export function onFiles(listener: (paths: string[]) => void): () => void {
  const handle = (event: Event) => {
    const detail: unknown = (event as CustomEvent).detail;
    const paths = Array.isArray(detail) ? detail.filter((path): path is string => typeof path === 'string' && path.length > 0) : [];
    if (paths.length) listener(paths);
  };
  window.addEventListener(FILES_EVENT, handle);
  return () => window.removeEventListener(FILES_EVENT, handle);
}
