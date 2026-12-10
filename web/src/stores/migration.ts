import type { AppStorageSnapshot, StoredProfile, StoredSendItem } from "../types";
import { PROTOCOL_VERSION } from "../types";
import {
  hasMigratedLegacyCmd,
  importBundleCmd,
  setPreferenceCmd,
} from "../services/storageService";
import { loadConnectionForm, loadSendDraft } from "../shared/preferences";
import { loadSerialProfiles } from "../shared/serial-profiles";
import { loadTcpProfiles, loadTcpServerProfiles } from "../shared/tcp-profiles";
import { loadUdpProfiles } from "../shared/udp-profiles";
import { defaultSendItems } from "./state";

const MIGRATED_PREF_KEY = "system.migrated_from_local_storage";

function collectLegacyProfiles(): StoredProfile[] {
  const profiles: StoredProfile[] = [];
  for (const p of loadTcpProfiles() ?? []) {
    profiles.push({
      id: p.id,
      kind: "tcp-client",
      name: p.name,
      config: { host: p.host, port: p.port },
    });
  }
  for (const p of loadTcpServerProfiles() ?? []) {
    profiles.push({
      id: p.id,
      kind: "tcp-server",
      name: p.name,
      config: { port: p.port },
    });
  }
  for (const p of loadUdpProfiles() ?? []) {
    profiles.push({
      id: p.id,
      kind: "udp",
      name: p.name,
      config: { host: p.host, port: p.port, remotePort: p.remotePort },
    });
  }
  for (const p of loadSerialProfiles() ?? []) {
    profiles.push({
      id: p.id,
      kind: "serial",
      name: p.name,
      config: {
        path: p.path,
        baudRate: p.baudRate,
        dataBits: p.dataBits,
        stopBits: p.stopBits,
        parity: p.parity,
        flowControl: p.flowControl,
      },
    });
  }
  return profiles;
}

function collectLegacySendItems(): StoredSendItem[] {
  try {
    const rawItems = localStorage.getItem("netbox.send-items");
    if (!rawItems) return defaultSendItems();
    const parsed = JSON.parse(rawItems);
    if (!Array.isArray(parsed)) return defaultSendItems();

    const items: StoredSendItem[] = parsed
      .filter((x) => x && typeof x.id === "string")
      .map((x, idx) => ({
        id: String(x.id),
        label: typeof x.label === "string" ? x.label : "",
        category: typeof x.category === "string" ? x.category : "",
        mode: x.mode === "text" ? "text" : "hex",
        content: typeof x.content === "string" ? x.content : "",
        encoding: x.encoding === "gbk" || x.encoding === "gb18030" ? x.encoding : "utf-8",
        loopMs: typeof x.loopMs === "number" ? x.loopMs : 0,
        sortOrder: idx,
      }));
    return items.length > 0 ? items : defaultSendItems();
  } catch {
    return defaultSendItems();
  }
}

function collectLegacyPreferences(): Record<string, unknown> {
  const prefs: Record<string, unknown> = {
    [MIGRATED_PREF_KEY]: true,
    connectionForm: loadConnectionForm(),
    sendDraft: loadSendDraft(),
  };
  const oldTheme = localStorage.getItem("netbox.theme");
  if (oldTheme) prefs.theme = oldTheme;
  const oldWidth = Number(localStorage.getItem("netbox.layout.sendWidth"));
  if (Number.isFinite(oldWidth) && oldWidth > 0) prefs.sendWidth = oldWidth;
  try {
    const oldLogPrefs = localStorage.getItem("netbox.log-prefs");
    if (oldLogPrefs) prefs.logPrefs = JSON.parse(oldLogPrefs);
  } catch {
    /* 忽略损坏的旧偏好 */
  }
  return prefs;
}

/** 从旧版 WebView localStorage 自动迁移数据到本地持久化存储（仅执行一次） */
export async function migrateLegacyLocalStorage(
  snapshot: AppStorageSnapshot,
): Promise<AppStorageSnapshot> {
  if (await hasMigratedLegacyCmd()) return snapshot;

  const hasExistingData = snapshot.profiles.length > 0 || snapshot.sendItems.length > 0;
  if (hasExistingData) {
    await setPreferenceCmd(MIGRATED_PREF_KEY, true);
    return snapshot;
  }

  return importBundleCmd({
    version: PROTOCOL_VERSION,
    exportedAt: Date.now(),
    profiles: collectLegacyProfiles(),
    sendItems: collectLegacySendItems(),
    preferences: collectLegacyPreferences(),
  });
}
