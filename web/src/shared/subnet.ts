/** IPv4 子网计算结果 */
export interface SubnetInfo {
  ip: string;
  cidr: number;
  mask: string;
  network: string;
  broadcast: string;
  firstHost: string;
  lastHost: string;
  usableHosts: number;
}

/** 将点分十进制 IPv4 转为无符号 32 位整数 */
export function parseIpv4(input: string): number | null {
  const parts = input.trim().split(".");
  if (parts.length !== 4) return null;
  let value = 0;
  for (const part of parts) {
    if (!/^\d{1,3}$/.test(part)) return null;
    const num = Number(part);
    if (num < 0 || num > 255) return null;
    value = ((value << 8) | num) >>> 0;
  }
  return value;
}

/** 将无符号 32 位整数格式化为点分十进制 IPv4 */
export function formatIpv4(num: number): string {
  const u = num >>> 0;
  return `${(u >>> 24) & 255}.${(u >>> 16) & 255}.${(u >>> 8) & 255}.${u & 255}`;
}

/** 将子网掩码（如 255.255.255.0）或 CIDR 前缀（如 /24 或 24）解析为 0..32 前缀长度 */
export function parsePrefix(maskOrCidr: string): number | null {
  const raw = maskOrCidr.trim();
  if (!raw) return null;
  const cidrMatch = /^\/?(\d{1,2})$/.exec(raw);
  if (cidrMatch) {
    const n = Number(cidrMatch[1]);
    return n >= 0 && n <= 32 ? n : null;
  }
  const maskNum = parseIpv4(raw);
  if (maskNum === null) return null;
  // 合法子网掩码的二进制必须是连续 1 后接连续 0
  if (maskNum === 0) return 0;
  const inverted = (~maskNum) >>> 0;
  if (((inverted + 1) & inverted) !== 0) return null;
  let prefix = 0;
  for (let bit = 31; bit >= 0; bit--) {
    if ((maskNum >>> bit) & 1) prefix += 1;
    else break;
  }
  return prefix;
}

/** 计算 IPv4 子网信息，支持 "192.168.1.10/24" 或单独传 IP + 掩码/CIDR */
export function calculateSubnet(ipInput: string, maskInput = ""): SubnetInfo | null {
  let ipStr = ipInput.trim();
  let maskStr = maskInput.trim();
  if (ipStr.includes("/")) {
    const [left, right] = ipStr.split("/");
    ipStr = left.trim();
    if (!maskStr) maskStr = right.trim();
  }
  const ipNum = parseIpv4(ipStr);
  const cidr = parsePrefix(maskStr || "24");
  if (ipNum === null || cidr === null) return null;

  const maskNum = cidr === 0 ? 0 : (0xffffffff << (32 - cidr)) >>> 0;
  const networkNum = (ipNum & maskNum) >>> 0;
  const broadcastNum = (networkNum | (~maskNum >>> 0)) >>> 0;

  let firstHostNum = networkNum;
  let lastHostNum = broadcastNum;
  let usableHosts = 1;
  if (cidr <= 30) {
    firstHostNum = (networkNum + 1) >>> 0;
    lastHostNum = (broadcastNum - 1) >>> 0;
    usableHosts = Math.max(0, 2 ** (32 - cidr) - 2);
  } else if (cidr === 31) {
    usableHosts = 2;
  }

  return {
    ip: formatIpv4(ipNum),
    cidr,
    mask: formatIpv4(maskNum),
    network: formatIpv4(networkNum),
    broadcast: formatIpv4(broadcastNum),
    firstHost: formatIpv4(firstHostNum),
    lastHost: formatIpv4(lastHostNum),
    usableHosts,
  };
}

/** 判断指定目标 IP 是否落在给定子网范围内 */
export function isIpInSubnet(targetIp: string, subnet: SubnetInfo): boolean | null {
  const target = parseIpv4(targetIp);
  const net = parseIpv4(subnet.network);
  const mask = parseIpv4(subnet.mask);
  if (target === null || net === null || mask === null) return null;
  return ((target & mask) >>> 0) === net;
}
