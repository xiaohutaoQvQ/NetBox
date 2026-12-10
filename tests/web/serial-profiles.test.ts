import assert from "node:assert/strict";
import { test } from "node:test";
import { isValidSerialProfile, loadSerialProfiles, saveSerialProfiles } from "../../web/src/shared/serial-profiles";

function memoryStorage() {
  const data = new Map<string, string>();
  return { getItem: (key: string) => data.get(key) ?? null, setItem: (key: string, value: string) => { data.set(key, value); } };
}
const profile = { id: "one", name: "串口", path: "/dev/cu.usbserial", baudRate: 9600, dataBits: 7, stopBits: 2, parity: "even", flowControl: true };

test("串口配置完整保存恢复，区分首次使用和主动清空", () => {
  const storage = memoryStorage();
  assert.equal(loadSerialProfiles(storage), null);
  assert.equal(saveSerialProfiles([profile], storage), true);
  assert.deepEqual(loadSerialProfiles(storage), [profile]);
  saveSerialProfiles([], storage);
  assert.deepEqual(loadSerialProfiles(storage), []);
});

test("串口配置拒绝无效设备和通信参数，损坏数据不阻止加载", () => {
  assert.equal(isValidSerialProfile(profile), true);
  for (const value of [{ ...profile, path: " " }, { ...profile, name: "" }, { ...profile, baudRate: 0 }, { ...profile, dataBits: 9 }, { ...profile, stopBits: 3 }, { ...profile, parity: "invalid" }]) {
    assert.equal(isValidSerialProfile(value), false);
  }
  const storage = memoryStorage();
  storage.setItem("netbox.serial-profiles", "{bad");
  assert.deepEqual(loadSerialProfiles(storage), []);
  storage.setItem("netbox.serial-profiles", JSON.stringify([profile, { ...profile, id: "bad", dataBits: 9 }]));
  assert.deepEqual(loadSerialProfiles(storage), [profile]);
  assert.equal(saveSerialProfiles([], { setItem: () => { throw new Error("denied"); } }), false);
});
