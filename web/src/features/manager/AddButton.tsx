import { Icon } from '../../ui/Icon';
import { canChooseFiles, chooseFiles } from './bridge';

/** Opens the Windows file chooser of the manager window. */
export function AddButton({ busy, autoFocus = false }: { busy: boolean; autoFocus?: boolean }) {
  return (
    <button type="button" id="mg-add" className="ed-add" autoFocus={autoFocus} disabled={busy || !canChooseFiles()} onClick={chooseFiles}>
      <Icon name="plus" size={18} />
      <span>Adicionar app</span>
    </button>
  );
}
