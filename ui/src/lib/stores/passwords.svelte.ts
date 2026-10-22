// Saved passwords (Windows Credential Manager on the engine side).
import { api } from '../api';

class PasswordsStore {
  supported = $state(false);
  list = $state<string[]>([]);
  loaded = $state(false);

  async load() {
    try {
      const r = await api.savedPasswords();
      this.supported = r.supported;
      this.list = r.passwords;
    } catch {
      this.supported = false;
    }
    this.loaded = true;
  }

  async set(list: string[]) {
    const clean = [...new Set(list.map((p) => p).filter((p) => p.length > 0))];
    this.list = clean;
    try {
      const r = await api.setSavedPasswords(clean);
      this.supported = r.supported;
      this.list = r.passwords;
    } catch (e) {
      console.error('setSavedPasswords failed', e);
    }
  }

  add(pw: string) {
    if (!pw || this.list.includes(pw)) return Promise.resolve();
    return this.set([...this.list, pw]);
  }

  remove(pw: string) {
    return this.set(this.list.filter((p) => p !== pw));
  }
}

export const passwords = new PasswordsStore();
