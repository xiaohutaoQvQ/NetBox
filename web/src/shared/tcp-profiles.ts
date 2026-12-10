/** Saved TCP client destinations are local preferences, independent of live connections. */
export interface TcpProfile {
  id: string;
  name: string;
  host: string;
  port: number;
}

const PROFILES_KEY = "netbox.tcp-client-profiles";

type Reader = Pick<Storage, "getItem">;
type Writer = Pick<Storage, "setItem">;

export function isValidTcpProfile(profile: Pick<TcpProfile, "name" | "host" | "port">): boolean {
  return !!profile.name.trim() && !!profile.host.trim() &&
    Number.isInteger(profile.port) && profile.port >= 1 && profile.port <= 65535;
}

/** null indicates that profiles have never been saved; [] is a deliberately empty list. */
export function loadTcpProfiles(storage?: Reader): TcpProfile[] | null {
  try {
    const raw = (storage ?? globalThis.localStorage).getItem(PROFILES_KEY);
    if (raw === null) return null;
    const value: unknown = JSON.parse(raw);
    if (!Array.isArray(value)) return [];
    return value.filter((item): item is TcpProfile =>
      item && typeof item.id === "string" && item.id.length > 0 &&
      typeof item.name === "string" && typeof item.host === "string" &&
      typeof item.port === "number" && isValidTcpProfile(item),
    );
  } catch { return []; }
}

export function saveTcpProfiles(profiles: TcpProfile[], storage?: Writer): boolean {
  try {
    (storage ?? globalThis.localStorage).setItem(PROFILES_KEY, JSON.stringify(profiles));
    return true;
  } catch { return false; }
}

const SERVER_PROFILES_KEY = "netbox.tcp-server-profiles";

export function isValidTcpServerProfile(profile: Pick<TcpProfile, "name" | "port">): boolean {
  return !!profile.name.trim() && Number.isInteger(profile.port) && profile.port >= 1 && profile.port <= 65535;
}

export function loadTcpServerProfiles(storage?: Reader): TcpProfile[] | null {
  try {
    const raw = (storage ?? globalThis.localStorage).getItem(SERVER_PROFILES_KEY);
    if (raw === null) return null;
    const value: unknown = JSON.parse(raw);
    if (!Array.isArray(value)) return [];
    return value.filter((item): item is TcpProfile =>
      item && typeof item.id === "string" && item.id.length > 0 &&
      typeof item.name === "string" && typeof item.host === "string" &&
      typeof item.port === "number" && isValidTcpServerProfile(item),
    );
  } catch { return []; }
}

export function saveTcpServerProfiles(profiles: TcpProfile[], storage?: Writer): boolean {
  try {
    (storage ?? globalThis.localStorage).setItem(SERVER_PROFILES_KEY, JSON.stringify(profiles));
    return true;
  } catch { return false; }
}
