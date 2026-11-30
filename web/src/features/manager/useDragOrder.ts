import { useRef, useState, type PointerEvent } from 'react';

const SLOP_PX = 6;

/**
 * Dragging an item of a list or a strip onto another with the mouse (or a pen or a finger). Pointer events, not the browser's drag and
 * drop: in the manager window that one is taken by the dragging of files. `over` is the item under the pointer; letting go there calls
 * `drop`. Items carry `data-drag="<id>"` inside the element given the handlers.
 */
export function useDragOrder<T extends string>(drop: (id: T, onto: T) => void) {
  const press = useRef<{ id: T; x: number; y: number; moved: boolean } | null>(null);
  const [dragging, setDragging] = useState<{ id: T; over: T | null } | null>(null);

  const under = (event: PointerEvent): T | null => {
    const item = document.elementFromPoint(event.clientX, event.clientY)?.closest<HTMLElement>('[data-drag]');
    return item && event.currentTarget.contains(item) ? (item.dataset.drag as T) : null;
  };
  const end = () => { press.current = null; setDragging(null); };

  return {
    dragging,
    handlers: {
      onPointerDown: (event: PointerEvent) => {
        // a button inside an item keeps its own click
        const target = event.target as Element;
        const item = target.closest<HTMLElement>('[data-drag]');
        if (event.button !== 0 || !item || target.closest('[data-no-drag]')) return;
        press.current = { id: item.dataset.drag as T, x: event.clientX, y: event.clientY, moved: false };
      },
      onPointerMove: (event: PointerEvent) => {
        const started = press.current;
        if (!started) return;
        if (!started.moved && Math.hypot(event.clientX - started.x, event.clientY - started.y) < SLOP_PX) return;
        if (!started.moved) { started.moved = true; event.currentTarget.setPointerCapture(event.pointerId); }
        setDragging({ id: started.id, over: under(event) });
      },
      onPointerUp: (event: PointerEvent) => {
        const started = press.current;
        const onto = started?.moved ? under(event) : null;
        end();
        if (started && onto && onto !== started.id) drop(started.id, onto);
      },
      onPointerCancel: end,
    },
  };
}
