import type { api, Day, Trip } from "./api";

export type TripRow = { key: string; date: string; day: Day };

/** Old connection keys must stay distinct even if their dates match. */
export function byCar(days: Record<string, Day>) {
  const groups = new Map<string, TripRow[]>();
  for (const key of Object.keys(days).sort().reverse()) {
    const [date, source = ""] = key.split("|");
    const rows = groups.get(source) ?? [];
    rows.push({ key, date, day: days[key] });
    groups.set(source, rows);
  }
  return groups;
}

export function tripCsv(headers: string[], car: string, rows: TripRow[], fields: (row: TripRow) => string[]) {
  const quote = (cell: string) => '"' + cell.replaceAll('"', '""') + '"';
  return "\uFEFF" + [headers, ...rows.map((row) => [car, row.date, ...fields(row)])]
    .map((cells) => cells.map(quote).join(",")).join("\r\n") + "\r\n";
}

// Dashboard and background reads share the same sampling interval. Wait for
// outstanding reads on stop so the final history refresh includes them.
export class TripSampler {
  private pending = new Set<Promise<unknown>>();
  private last = -Infinity;

  due(now: number) {
    return !this.pending.size && now - this.last >= 800;
  }

  async read(read: typeof api.obdRead, pids: number[], trip?: Trip) {
    const request = read(pids, trip);
    this.pending.add(request);
    try {
      const result = await request;
      this.last = performance.now();
      return result;
    } finally {
      this.pending.delete(request);
    }
  }

  async stop(finalRead: () => Promise<void>, flush: () => Promise<void>) {
    await this.finish();
    // Persist earlier readings even if the car no longer answers.
    try {
      await finalRead();
    } finally {
      await flush();
    }
  }

  finish() {
    return Promise.allSettled(this.pending);
  }
}

/** Keep columns aligned when the user changes selections between drives. */
export function recordedIds(rows: TripRow[]) {
  return [...new Set(rows.flatMap(({ day }) => Object.keys(day.readings ?? {}).map(Number)))].sort((a,b) => a-b);
}

/** A collapsed car must not leave empty columns in the live table. */
export function tableIds(selected: { id: number }[], groups: Map<string, TripRow[]>, expanded: ReadonlySet<string>) {
  const visible = [...groups].flatMap(([source, rows]) => expanded.has(source) ? rows : []);
  return [...new Set([...selected.map((p) => p.id), ...recordedIds(visible)])];
}
