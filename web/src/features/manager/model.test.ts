import { describe, expect, it } from 'vitest';
import { changesOf, draftOf, fileName, isDirty, Refused, refusalText, type ManagedApp } from './model';

const app: ManagedApp = { id: 'x000000000001', name: 'Jogo', originalName: 'game', source: 'custom', hidden: false, hasIcon: true, iconVersion: 'a', missing: false, renamed: true, ownIcon: false, path: 'C:\\g\\game.exe', args: '-w', cwd: '' };

describe('draft', () => {
  it('starts equal to the app, with nothing to save', () => {
    const draft = draftOf(app);
    expect(isDirty(app, draft)).toBe(false);
    expect(changesOf(app, draft)).toEqual([]);
  });

  it('asks only for what changed, settings before the name and the picture', () => {
    const picture = new Blob(['x']);
    const draft = { name: ' Meu jogo ', args: '-f', cwd: 'C:\\g', picture };
    expect(isDirty(app, draft)).toBe(true);
    expect(changesOf(app, draft)).toEqual([{ what: 'settings', args: '-f', cwd: 'C:\\g' }, { what: 'name', name: 'Meu jogo' }, { what: 'picture', picture }]);
  });

  it('gives the original name back when it is typed again', () => {
    expect(changesOf(app, { ...draftOf(app), name: 'game' })).toEqual([{ what: 'original-name' }]);
  });

  it('takes a picture away only when there is one of the person', () => {
    expect(changesOf(app, { ...draftOf(app), picture: 'original' })).toEqual([]);
    expect(changesOf({ ...app, ownIcon: true }, { ...draftOf(app), picture: 'original' })).toEqual([{ what: 'original-picture' }]);
  });

  it('never changes the file settings of a pinned app', () => {
    const pinned: ManagedApp = { ...app, source: 'taskbar', args: undefined, cwd: undefined };
    const draft = { ...draftOf(pinned), args: 'x' };
    expect(isDirty(pinned, draft)).toBe(false);
    expect(changesOf(pinned, draft)).toEqual([]);
  });
});

describe('words', () => {
  it('explains a refusal in Portuguese', () => {
    expect(refusalText(new Refused(400, 'network', [], 'x'))).toMatch(/rede/);
    expect(refusalText(new Refused(401, null, [], 'unauthorized'))).toMatch(/permissão/);
    expect(refusalText(new Refused(500, null, [], 'boom'))).toBe('o PC recusou (boom)');
  });

  it('shows a file by its name', () => {
    expect(fileName('C:\\a\\b c.lnk')).toBe('b c.lnk');
    expect(fileName('x.exe')).toBe('x.exe');
  });
});
