/**
 * The key the manager window of the PC (`ssd-manager`) hands to the panel it shows: it puts it in `window.__ssdManagerKey` and says so with
 * the `ssd-manager-key` event, again every few seconds. In a phone or in a browser nothing ever does, and the manager's parts stay away.
 */
declare global {
  interface Window { __ssdManagerKey?: string }
}

export const KEY_EVENT = 'ssd-manager-key';

export const managerKey = {
  subscribe(listener: () => void): () => void {
    window.addEventListener(KEY_EVENT, listener);
    return () => window.removeEventListener(KEY_EVENT, listener);
  },
  /** the same text until the PC hands over another one */
  get: (): string | null => window.__ssdManagerKey ?? null,
};
