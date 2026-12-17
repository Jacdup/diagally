// What the standard OBD-II fault codes (SAE J2012) mean, from obdex (CC0):
// public/obd-codes.json, which tools/gen_obd_codes.py writes. Manufacturers'
// own codes, such as P1xxx, aren't in it.

export type CodeInfo = {
  title: string;
  description: string;
  causes: { likelihood: "high" | "medium" | "low"; text: string }[];
  symptoms: string[];
};

let loading: Promise<Record<string, CodeInfo>> | undefined;

/** Every standard code's meaning, by code. 12 MB, so fetched once, when first wanted. */
export function meanings(): Promise<Record<string, CodeInfo>> {
  loading ??= fetch("/obd-codes.json").then((reply) =>
    reply.ok ? reply.json() : Promise.reject(new Error(`obd-codes.json: ${reply.status}`)),
  ).catch((error) => {
    loading = undefined;
    throw error;
  });
  return loading;
}
