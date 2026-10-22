import type { Backend } from './types';
import { createMockBackend } from './mock';
import { createTauriBackend } from './tauri';

export * from './types';

/** True when running inside the Tauri shell. */
export const inTauri: boolean = typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window;

/** The backend used by the whole UI: the real engine in Tauri, a fake one in a plain browser. */
export const api: Backend = inTauri ? createTauriBackend() : createMockBackend();
