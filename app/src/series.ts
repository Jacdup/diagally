import type { TripPoint } from "./api";
import type { Sample } from "./dashboards";

export function livePoints(samples: Sample[], id: number): TripPoint[] {
  const points: TripPoint[] = [];
  let gap = true;
  for (const {time, values} of samples) {
    const value = values[id];
    if (Number.isFinite(value)) points.push([time, value, gap]);
    gap = !Number.isFinite(value);
  }
  return points;
}

export function nearest(points: TripPoint[], time: number): number {
  let left = 0, right = points.length - 1;
  while (left < right) {
    const mid = (left + right) >>> 1;
    if (points[mid][0] < time) left = mid + 1;
    else right = mid;
  }
  return left && time - points[left-1][0] < points[left][0] - time ? left - 1 : left;
}

/** Navigate by sample so even irregularly spaced readings are reachable. */
export function moveCursor(points: TripPoint[], index: number, key: string) {
  switch (key) {
    case "Home": return points[0]?.[0];
    case "End": return points.at(-1)?.[0];
    case "ArrowDown":
    case "ArrowLeft": return points[Math.max(0, index - 1)]?.[0];
    case "ArrowUp":
    case "ArrowRight": return points[Math.min(points.length - 1, index + 1)]?.[0];
  }
}

/** One horizontal pixel can represent many readings. Keep its first, last
 * and both extremes in time order, retaining the original data for inspection. */
export function plot(points: TripPoint[], stepped: boolean) {
  const first = points[0][0], last = points[points.length - 1][0];
  let high = points[0][1], low = high;
  for (const [, value] of points) {
    high = Math.max(high, value);
    low = Math.min(low, value);
  }
  const x = (time: number) => last === first ? 300 : 600 * (time - first) / (last - first);
  const y = (value: number) => high === low ? 100 : 6 + 188 * (high - value) / (high - low);
  const breaks = (i: number) => !i || points[i][2] || points[i][0] - points[i-1][0] >= 5000;
  let path = "";
  for (let start = 0; start < points.length;) {
    const column = Math.floor(x(points[start][0]));
    let min = start, max = start, end = start + 1;
    while (end < points.length && !breaks(end) && Math.floor(x(points[end][0])) === column) {
      if (points[end][1] < points[min][1]) min = end;
      if (points[end][1] > points[max][1]) max = end;
      end++;
    }
    for (const i of new Set([start, Math.min(min,max), Math.max(min,max), end-1])) {
      const px = x(points[i][0]).toFixed(1), py = y(points[i][1]).toFixed(1);
      // A round cap on a zero-length line makes isolated samples visible.
      path += breaks(i) ? `M${px},${py}h0` : stepped ? `H${px}V${py}` : `L${px},${py}`;
    }
    start = end;
  }
  return { first, last, low, high, x, y, path };
}
