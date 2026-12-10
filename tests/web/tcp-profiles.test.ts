import assert from "node:assert/strict";
import { test } from "node:test";
import {
  isValidTcpProfile, loadTcpProfiles, saveTcpProfiles,
  isValidTcpServerProfile, loadTcpServerProfiles, saveTcpServerProfiles,
} from "../../web/src/shared/tcp-profiles";

function memoryStorage() {
  const data = new Map<string, string>();
  return {
    getItem: (key: string) => data.get(key) ?? null,
    setItem: (key: string, value: string) => { data.set(key, value); },
  };
}

test("TCP 配置保存、恢复，区分尚未保存和主动清空", () => {
  const storage = memoryStorage();
  assert.equal(loadTcpProfiles(storage), null);
  const profiles = [{ id: "one", name: "打印机", host: "10.0.0.7", port: 9100 }];
  assert.equal(saveTcpProfiles(profiles, storage), true);
  assert.deepEqual(loadTcpProfiles(storage), profiles);
  saveTcpProfiles([], storage);
  assert.deepEqual(loadTcpProfiles(storage), []);
});

test("TCP 配置拒绝空名称、空地址及非法端口，并安全处理损坏数据", () => {
  const valid = { name: "测试", host: "localhost", port: 80 };
  assert.equal(isValidTcpProfile(valid), true);
  for (const invalid of [{ ...valid, name: " " }, { ...valid, host: " " }, { ...valid, port: 0 }, { ...valid, port: 65536 }, { ...valid, port: 2.5 }]) {
    assert.equal(isValidTcpProfile(invalid), false);
  }
  const storage = memoryStorage();
  storage.setItem("netbox.tcp-client-profiles", "{bad json");
  assert.deepEqual(loadTcpProfiles(storage), []);
  storage.setItem("netbox.tcp-client-profiles", JSON.stringify([{ id: "ok", ...valid }, { id: "bad", ...valid, port: 0 }]));
  assert.deepEqual(loadTcpProfiles(storage), [{ id: "ok", ...valid }]);
  assert.equal(saveTcpProfiles([], { setItem: () => { throw new Error("denied"); } }), false);
});


test("TCP 服务端配置独立保存，并验证监听端口", () => {
  const storage = memoryStorage();
  const client = [{ id: "client", name: "打印机", host: "10.0.0.7", port: 9100 }];
  const server = [{ id: "server", name: "监听服务", host: "", port: 9000 }];
  assert.equal(loadTcpServerProfiles(storage), null);
  assert.equal(saveTcpProfiles(client, storage), true);
  assert.equal(saveTcpServerProfiles(server, storage), true);
  assert.deepEqual(loadTcpProfiles(storage), client);
  assert.deepEqual(loadTcpServerProfiles(storage), server);
  assert.equal(isValidTcpServerProfile({ name: "监听", port: 65535 }), true);
  for (const port of [0, -1, 65536, 1.5]) assert.equal(isValidTcpServerProfile({ name: "监听", port }), false);
  assert.equal(isValidTcpServerProfile({ name: " ", port: 9000 }), false);
  saveTcpServerProfiles([], storage);
  assert.deepEqual(loadTcpServerProfiles(storage), []);
  assert.deepEqual(loadTcpProfiles(storage), client);
  storage.setItem("netbox.tcp-server-profiles", "{bad");
  assert.deepEqual(loadTcpServerProfiles(storage), []);
  assert.equal(saveTcpServerProfiles(server, { setItem: () => { throw new Error("denied"); } }), false);
});
