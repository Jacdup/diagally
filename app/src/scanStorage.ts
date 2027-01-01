import type { SavedScan } from "./scanHistory";
import { writable } from "svelte/store";

const preference = "saveOverviewScans";
export const saveOverviewScans = writable(localStorage.getItem(preference) !== "false");

export function setScanSaving(enabled: boolean) {
  localStorage.setItem(preference, String(enabled));
  saveOverviewScans.set(enabled);
}

/** One entry per scan. The generated key orders scans even when two dates
 * coincide. Only report success once the transaction has committed. */
function access<T>(mode: IDBTransactionMode, run: (store: IDBObjectStore) => () => T) {
  return new Promise<T>((resolve, reject) => {
    const open = indexedDB.open("scan-history", 1);
    open.onupgradeneeded = () => {
      const scans = open.result.createObjectStore("scans", { autoIncrement: true });
      scans.createIndex("vehicle", "vehicle");
    };
    open.onerror = () => reject(open.error);
    open.onsuccess = () => {
      const database = open.result;
      try {
        const transaction = database.transaction("scans", mode);
        const result = run(transaction.objectStore("scans"));
        transaction.oncomplete = () => resolve(result());
        transaction.onabort = () => reject(transaction.error);
      } catch (error) {
        reject(error);
      } finally {
        database.close();
      }
    };
  });
}

export function saveScan(scan: SavedScan) {
  return access("readwrite", store => {
    store.add(scan);
    return () => {};
  });
}

export function loadScans(vehicle: string) {
  return access("readonly", store => {
    const request = store.index("vehicle").getAll(vehicle);
    return () => request.result as SavedScan[];
  });
}

/** Enumerate only index keys until the owner explicitly selects a history. */
export function historyKeys() {
  return access("readonly", store => {
    const keys: string[] = [];
    const request = store.index("vehicle").openKeyCursor(null, "nextunique");
    request.onsuccess = () => {
      const cursor = request.result;
      if (!cursor) return;
      keys.push(String(cursor.key));
      cursor.continue();
    };
    return () => keys;
  });
}
