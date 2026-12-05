/** Whether the manager's screen is open. */
const listeners = new Set<() => void>();
let open = false;

const set = (next: boolean) => {
  if (open === next) return;
  open = next;
  for (const listener of listeners) listener();
};

export const managerStore = {
  subscribe(listener: () => void): () => void {
    listeners.add(listener);
    return () => listeners.delete(listener);
  },
  isOpen: (): boolean => open,
  open: () => set(true),
  close: () => set(false),
};
