use std::net::UdpSocket;

pub use crate::models::LocalAddressInfo;

/// 获取本机活跃的局域网 IPv4 地址（零额外依赖，跨平台可用）
pub fn list_local_addresses() -> Vec<LocalAddressInfo> {
    let mut list = Vec::new();
    let mut seen = std::collections::HashSet::new();

    // 通过 UDP 路由探测获取默认出网局域网 IP（不实际发送任何网络包）
    for target in ["8.8.8.8:80", "1.1.1.1:80", "192.168.1.1:80", "10.0.0.1:80"] {
        if let Ok(sock) = UdpSocket::bind("0.0.0.0:0") {
            if sock.connect(target).is_ok() {
                if let Ok(local) = sock.local_addr() {
                    let ip = local.ip().to_string();
                    if !local.ip().is_loopback() && seen.insert(ip.clone()) {
                        list.push(LocalAddressInfo {
                            ip,
                            family: if local.is_ipv4() { "IPv4" } else { "IPv6" }.to_string(),
                            label: "局域网首选地址".to_string(),
                        });
                    }
                }
            }
        }
    }

    // Unix 平台补充枚举所有非回环接口地址
    #[cfg(unix)]
    {
        for (iface, ip, family) in list_unix_interfaces() {
            if seen.insert(ip.clone()) {
                list.push(LocalAddressInfo {
                    ip,
                    family,
                    label: iface,
                });
            }
        }
    }

    list.push(LocalAddressInfo {
        ip: "127.0.0.1".to_string(),
        family: "IPv4".to_string(),
        label: "本机回环".to_string(),
    });
    list
}

#[cfg(unix)]
fn list_unix_interfaces() -> Vec<(String, String, String)> {
    use std::ffi::CStr;
    use std::net::Ipv4Addr;

    let mut out = Vec::new();
    let mut addrs: *mut libc::ifaddrs = std::ptr::null_mut();
    if unsafe { libc::getifaddrs(&mut addrs) } != 0 || addrs.is_null() {
        return out;
    }

    let mut cur = addrs;
    while !cur.is_null() {
        let ifa = unsafe { &*cur };
        if !ifa.ifa_addr.is_null() && !ifa.ifa_name.is_null() {
            let family = unsafe { (*ifa.ifa_addr).sa_family } as i32;
            let name = unsafe { CStr::from_ptr(ifa.ifa_name) }
                .to_string_lossy()
                .into_owned();
            if family == libc::AF_INET {
                let sin = unsafe { &*(ifa.ifa_addr as *const libc::sockaddr_in) };
                let ip = Ipv4Addr::from(u32::from_be(sin.sin_addr.s_addr));
                if !ip.is_loopback() && !ip.is_link_local() {
                    out.push((name, ip.to_string(), "IPv4".to_string()));
                }
            }
        }
        cur = ifa.ifa_next;
    }
    unsafe { libc::freeifaddrs(addrs) };
    out
}

/// 构造并发送 Wake-on-LAN 魔术包（6 字节 0xFF + 16 次重复目标 6 字节 MAC，共 102 字节）
pub fn send_wol_packet(mac: &str, broadcast_addr: &str, port: u16) -> Result<String, String> {
    let mac_bytes = parse_mac_address(mac)?;
    let mut packet = Vec::with_capacity(102);
    packet.extend_from_slice(&[0xFF; 6]);
    for _ in 0..16 {
        packet.extend_from_slice(&mac_bytes);
    }

    let target = format!(
        "{}:{}",
        if broadcast_addr.trim().is_empty() {
            "255.255.255.255"
        } else {
            broadcast_addr.trim()
        },
        if port == 0 { 9 } else { port }
    );

    let sock = UdpSocket::bind("0.0.0.0:0").map_err(|e| format!("创建 UDP 套接字失败：{e}"))?;
    sock.set_broadcast(true)
        .map_err(|e| format!("开启 UDP 广播失败：{e}"))?;
    sock.send_to(&packet, &target)
        .map_err(|e| format!("发送 WOL 唤醒包失败：{e}"))?;

    Ok(format!("已向 {target} 发送 WOL 魔术包（102 B）"))
}

/// 解析 MAC 地址（支持 AA:BB:CC:DD:EE:FF、AA-BB-CC-DD-EE-FF、AABBCCDDEEFF）
pub fn parse_mac_address(mac: &str) -> Result<[u8; 6], String> {
    let hex: String = mac.chars().filter(|c| c.is_ascii_hexdigit()).collect();
    if hex.len() != 12 {
        return Err("MAC 地址格式无效，需包含 12 位十六进制字符（如 AA:BB:CC:DD:EE:FF）".to_string());
    }
    let mut out = [0u8; 6];
    for i in 0..6 {
        out[i] = u8::from_str_radix(&hex[i * 2..i * 2 + 2], 16)
            .map_err(|_| "MAC 地址包含非法十六进制字符".to_string())?;
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_mac_and_local_addresses() {
        let mac = parse_mac_address("AA:BB:CC:DD:EE:FF").unwrap();
        assert_eq!(mac, [0xAA, 0xBB, 0xCC, 0xDD, 0xEE, 0xFF]);
        assert_eq!(
            parse_mac_address("00-11-22-33-44-55").unwrap(),
            [0x00, 0x11, 0x22, 0x33, 0x44, 0x55]
        );
        assert!(parse_mac_address("AA:BB").is_err());

        let ips = list_local_addresses();
        assert!(ips.iter().any(|x| x.ip == "127.0.0.1"));
    }
}
