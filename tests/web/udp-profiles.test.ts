import assert from "node:assert/strict";
import { test } from "node:test";
import { isValidUdpProfile, loadUdpProfiles, saveUdpProfiles } from "../../web/src/shared/udp-profiles";
import { loadTcpProfiles, saveTcpProfiles } from "../../web/src/shared/tcp-profiles";

function memoryStorage() {
  const data = new Map<string, string>();
  return { getItem: (key: string) => data.get(key) ?? null, setItem: (key: string, value: string) => { data.set(key, value); } };
}

test("UDP 配置独立保存、恢复，包括空远端和自动分配本地端口", () => {
  const storage = memoryStorage();
  const udp = [{ id: "udp", name: "接收", host: "", port: 0, remotePort: 0 }, { id: "remote", name: "目标", host: "10.0.0.1", port: 9001, remotePort: 9000 }];
  const tcp = [{ id: "tcp", name: "TCP", host: "localhost", port: 9100 }];
  assert.equal(loadUdpProfiles(storage), null);
  assert.equal(saveUdpProfiles(udp, storage), true);
  saveTcpProfiles(tcp, storage);
  assert.deepEqual(loadUdpProfiles(storage), udp);
  assert.deepEqual(loadTcpProfiles(storage), tcp);
  saveUdpProfiles([], storage);
  assert.deepEqual(loadUdpProfiles(storage), []);
  assert.deepEqual(loadTcpProfiles(storage), tcp);
});

test("UDP 配置校验端口、损坏数据和存储失败", () => {
  const valid = { name: "udp", port: 9001, remotePort: 0 };
  assert.equal(isValidUdpProfile(valid), true);
  assert.equal(isValidUdpProfile({ ...valid, name: " " }), false);
  for (const port of [-1, 65536, 0.5]) {
    assert.equal(isValidUdpProfile({ ...valid, port }), false);
    assert.equal(isValidUdpProfile({ ...valid, remotePort: port }), false);
  }
  const storage = memoryStorage();
  storage.setItem("netbox.udp-profiles", "{bad");
  assert.deepEqual(loadUdpProfiles(storage), []);
  storage.setItem("netbox.udp-profiles", JSON.stringify([{ id: "good", ...valid, host: "" }, { id: "bad", ...valid, host: "", port: -1 }]));
  assert.deepEqual(loadUdpProfiles(storage), [{ id: "good", ...valid, host: "" }]);
  assert.equal(saveUdpProfiles([], { setItem: () => { throw new Error("denied"); } }), false);
});
