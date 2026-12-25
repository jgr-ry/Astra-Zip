import { beforeEach, describe, expect, it, vi } from 'vitest';

const report = { files: 1, dirs: 0, bytes: 1, skipped: 0, warnings: [] as string[], dest: 'C:\\out', elapsedMs: 1 };
const toasts = { success: vi.fn(), error: vi.fn(), info: vi.fn(), show: vi.fn() };
const archive = { opened: { id: 1, info: { path: 'C:\\a.zip' } } as object | null, folder: '', parents: [], clear: vi.fn() };

vi.mock('../api', () => ({ api: { extract: vi.fn() }, toAzError: (e: unknown) => e }));
vi.mock('./archive.svelte', () => ({ archive }));
vi.mock('./jobs.svelte', () => ({ jobs: { run: async () => report, lastElapsedMs: 0 } }));
vi.mock('./settings.svelte', () => ({ settings: { value: { threads: 0 }, sys: {} } }));
vi.mock('./toasts.svelte', () => ({ toasts }));
vi.mock('./ui.svelte', () => ({ ui: {} }));
vi.mock('./pending.svelte', () => ({ pending: {} }));
vi.mock('./recents.svelte', () => ({ recents: { refresh: vi.fn() } }));
vi.mock('../i18n/index.svelte', () => ({ t: (k: string) => k, i18n: { duration: String, size: String } }));

const { extract } = await import('./actions');
const req = { dest: 'C:\\out', createFolder: false, selection: [], flatten: false, overwrite: 'ask' as const, openAfter: false };

describe('extract', () => {
  beforeEach(() => {
    vi.clearAllMocks();
    report.warnings = [];
    report.skipped = 0;
  });
  it('says when some files could not be extracted', async () => {
    report.warnings = ['photo.jpg: bad checksum'];
    await extract(req);
    expect(toasts.error).toHaveBeenCalledWith(expect.anything(), expect.stringContaining('photo.jpg'));
  });
  it('never says the archive was deleted when it was kept', async () => {
    report.warnings = ['photo.jpg: bad checksum'];
    await extract({ ...req, deleteAfter: true });
    expect(toasts.success).not.toHaveBeenCalledWith('extract.deletedToast', expect.anything());
    expect(archive.clear).not.toHaveBeenCalled();
    report.warnings = [];
    report.skipped = 1;
    await extract({ ...req, deleteAfter: true });
    expect(toasts.success).not.toHaveBeenCalledWith('extract.deletedToast', expect.anything());
    report.skipped = 0;
    await extract({ ...req, deleteAfter: true });
    expect(toasts.success).toHaveBeenCalledWith('extract.deletedToast', expect.anything());
  });
});
