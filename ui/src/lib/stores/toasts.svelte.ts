export interface ToastAction {
  label: string;
  run: () => void;
}

export interface Toast {
  id: number;
  message: string;
  detail?: string;
  tone: 'success' | 'error' | 'info';
  action?: ToastAction;
  timeout: number;
}

class Toasts {
  list = $state<Toast[]>([]);
  #next = 1;
  #timers = new Map<number, ReturnType<typeof setTimeout>>();

  show(t: Omit<Toast, 'id' | 'timeout'> & { timeout?: number }): number {
    const id = this.#next++;
    const toast: Toast = { timeout: t.action ? 7000 : 4500, ...t, id };
    this.list = [...this.list.slice(-3), toast];
    this.#arm(toast);
    return id;
  }

  success(message: string, action?: ToastAction, detail?: string) {
    return this.show({ message, tone: 'success', action, detail });
  }
  error(message: string, detail?: string, action?: ToastAction) {
    return this.show({ message, tone: 'error', detail, action, timeout: 8000 });
  }
  info(message: string) {
    return this.show({ message, tone: 'info' });
  }

  dismiss(id: number) {
    clearTimeout(this.#timers.get(id));
    this.#timers.delete(id);
    this.list = this.list.filter((t) => t.id !== id);
  }

  /** Pause auto-dismiss while hovered. */
  hold(id: number) {
    clearTimeout(this.#timers.get(id));
  }
  release(id: number) {
    const t = this.list.find((x) => x.id === id);
    if (t) this.#arm({ ...t, timeout: 2500 });
  }

  #arm(t: Toast) {
    if (t.timeout <= 0) return;
    this.#timers.set(
      t.id,
      setTimeout(() => this.dismiss(t.id), t.timeout),
    );
  }
}

export const toasts = new Toasts();
