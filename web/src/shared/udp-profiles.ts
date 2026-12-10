/** UDP profiles keep the optional default destination separate from active sockets. */
export interface UdpProfile {
  id: string;
  name: string;
  host: string;
  port: number;
  remotePort: number;
}

const UDP_PROFILES_KEY = "netbox.udp-profiles";
type Reader = Pick<Storage, "getItem">;
type Writer = Pick<Storage, "setItem">;

export function isValidUdpProfile(profile: Pick<UdpProfile, "name" | "port" | "remotePort">): boolean {
  return !!profile.name.trim() && Number.isInteger(profile.port) && profile.port >= 0 && profile.port <= 65535 &&
    Number.isInteger(profile.remotePort) && profile.remotePort >= 0 && profile.remotePort <= 65535;
}

/** A missing key differs from an intentionally cleared configuration list. */
export function loadUdpProfiles(storage?: Reader): UdpProfile[] | null {
  try {
    const raw = (storage ?? globalThis.localStorage).getItem(UDP_PROFILES_KEY);
    if (raw === null) return null;
    const value: unknown = JSON.parse(raw);
    if (!Array.isArray(value)) return [];
    return value.filter((item): item is UdpProfile =>
      item && typeof item.id === "string" && item.id.length > 0 &&
      typeof item.name === "string" && typeof item.host === "string" &&
      typeof item.port === "number" && typeof item.remotePort === "number" && isValidUdpProfile(item),
    );
  } catch { return []; }
}

export function saveUdpProfiles(profiles: UdpProfile[], storage?: Writer): boolean {
  try {
    (storage ?? globalThis.localStorage).setItem(UDP_PROFILES_KEY, JSON.stringify(profiles));
    return true;
  } catch { return false; }
}
