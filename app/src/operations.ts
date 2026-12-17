import { writable } from "svelte/store";

/** Keep the initiating screen mounted until a state-changing command settles.
 * The request number also isolates delayed events from previous screens. */
export class Operations {
  readonly busy = writable(false);
  private next = 0;
  private active = 0;

  current(request: number) {
    return request !== 0 && this.active === request;
  }

  /** Subscribe before invoking, and ignore queued events even after unlisten. */
  withProgress<P, T>(
    listen: (handle: (event: P & { request: number }) => void) => Promise<() => void>,
    update: (progress: P) => void,
    command: (request: number) => Promise<T>,
  ): Promise<T> {
    return this.run(async (request) => {
      const stop = await listen((event) => {
        if (event.request === request && this.current(request)) update(event);
      });
      try {
        return await command(request);
      } finally {
        stop();
      }
    });
  }

  async run<T>(job: (request: number) => Promise<T>): Promise<T> {
    if (this.active) throw new Error("Another diagnostic operation is in progress.");
    this.active = ++this.next;
    this.busy.set(true);
    try {
      return await job(this.active);
    } finally {
      this.active = 0;
      this.busy.set(false);
    }
  }
}

export const operations = new Operations();
export const operating = operations.busy;
