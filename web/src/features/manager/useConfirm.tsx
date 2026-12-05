import { useCallback, type ReactNode } from 'react';
import { Icon } from '../../ui/Icon';
import { useSheets } from '../../ui/Sheets';

export interface Question {
  title: string;
  body: ReactNode;
  /** the button that goes on; without it there is only one way out, to read and close */
  confirm?: string;
  cancel: string;
  danger?: boolean;
  onConfirm?: () => void;
}

/** A sheet that asks before something is lost. The keyboard starts on the safe button and returns where it was afterwards. */
export function useConfirm(): (question: Question) => void {
  const sheets = useSheets();
  return useCallback((question: Question) => {
    const before = document.activeElement as HTMLElement | null;
    sheets.open(question.title, (close) => {
      const done = () => { close(); requestAnimationFrame(() => before?.focus?.()); };
      return (
        <>
          <header data-tone={question.danger ? 'danger' : 'warn'}><Icon name={question.danger ? 'close' : 'more'} /><h2>{question.title}</h2></header>
          {question.body}
          <div className="sheet-actions">
            <button type="button" className="mg-cancel" autoFocus onClick={done}>{question.cancel}</button>
            {question.confirm && <button type="button" className="mg-confirm" onClick={() => { done(); question.onConfirm?.(); }}>{question.confirm}</button>}
          </div>
        </>
      );
    });
  }, [sheets]);
}
