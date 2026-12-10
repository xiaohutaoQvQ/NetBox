export interface SerialProfile {
  id: string;
  name: string;
  path: string;
  baudRate: number;
  dataBits: number;
  stopBits: number;
  parity: string;
  flowControl: boolean;
}

const KEY = "netbox.serial-profiles";
type Reader = Pick<Storage, "getItem">;
type Writer = Pick<Storage, "setItem">;

export function isValidSerialProfile(profile: Omit<SerialProfile, "id">): boolean {
  return !!profile.name.trim() && !!profile.path.trim() && Number.isInteger(profile.baudRate) && profile.baudRate > 0 &&
    [5, 6, 7, 8].includes(profile.dataBits) && [1, 2].includes(profile.stopBits) &&
    ["none", "even", "odd"].includes(profile.parity) && typeof profile.flowControl === "boolean";
}

export function loadSerialProfiles(storage?: Reader): SerialProfile[] | null {
  try {
    const raw = (storage ?? globalThis.localStorage).getItem(KEY);
    if (raw === null) return null;
    const value: unknown = JSON.parse(raw);
    if (!Array.isArray(value)) return [];
    return value.filter((item): item is SerialProfile => item && typeof item.id === "string" && !!item.id &&
      typeof item.name === "string" && typeof item.path === "string" && typeof item.baudRate === "number" &&
      typeof item.dataBits === "number" && typeof item.stopBits === "number" && typeof item.parity === "string" &&
      isValidSerialProfile(item));
  } catch { return []; }
}

export function saveSerialProfiles(profiles: SerialProfile[], storage?: Writer): boolean {
  try {
    (storage ?? globalThis.localStorage).setItem(KEY, JSON.stringify(profiles));
    return true;
  } catch { return false; }
}
