import { api, type RecentArchive } from '../api';

class Recents {
  list = $state<RecentArchive[]>([]);
  loaded = $state(false);

  async refresh() {
    try {
      this.list = await api.recentArchives();
    } catch {
      this.list = [];
    }
    this.loaded = true;
  }

  async clear() {
    this.list = [];
    await api.clearRecent().catch(() => {});
  }
}

export const recents = new Recents();
