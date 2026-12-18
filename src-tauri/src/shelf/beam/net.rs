//! Which address Mimi lists for the phone: the PC's Wi-Fi or Ethernet address on a home network.
//! A pure filter (tested) over a plain list; `adapters()` fills the list from Windows.
use std::net::Ipv4Addr;

#[derive(Clone, Debug, PartialEq)]
pub struct Nic {
    pub name: String,
    pub desc: String,
    /// IANA ifType: 6 Ethernet, 71 Wi-Fi.
    pub kind: u32,
    pub up: bool,
    pub ip: Ipv4Addr,
    pub gateway: bool,
}

/// Words in an adapter description that mark a virtual, tunnel or VPN adapter.
const VIRTUAL: [&str; 15] = [
    "hyper-v", "vethernet", "vmware", "virtualbox", "virtual", "wsl", "tap-", "tap ", "wintun", "wireguard", "tailscale", "vpn", "zerotier", "tunnel", "tun ",
];

/// 10/8, 172.16/12, 192.168/16 only (not 169.254 link-local, not 100.64/10 carrier-grade NAT).
pub fn private(ip: Ipv4Addr) -> bool {
    ip.is_private()
}

pub fn usable(n: &Nic) -> bool {
    let text = format!("{} {}", n.name, n.desc).to_ascii_lowercase();
    (n.kind == 6 || n.kind == 71) && n.up && n.gateway && private(n.ip) && !VIRTUAL.iter().any(|w| text.contains(w))
}

pub fn pick(all: &[Nic]) -> Vec<Nic> {
    let mut out: Vec<Nic> = Vec::new();
    for n in all.iter().filter(|n| usable(n)) {
        if !out.iter().any(|o| o.ip == n.ip) {
            out.push(n.clone());
        }
    }
    out
}

#[cfg(windows)]
pub fn adapters() -> Vec<Nic> {
    use w62::Win32::NetworkManagement::IpHelper::{GAA_FLAG_INCLUDE_GATEWAYS, GetAdaptersAddresses, IP_ADAPTER_ADDRESSES_LH};
    const AF_INET: u32 = 2;
    let mut size = 32 * 1024u32;
    // u64 backing: the structure needs 8-byte alignment.
    let mut buf: Vec<u64> = Vec::new();
    for _ in 0..3 {
        buf = vec![0u64; (size as usize).div_ceil(8)];
        let p = buf.as_mut_ptr() as *mut IP_ADAPTER_ADDRESSES_LH;
        // 111 = ERROR_BUFFER_OVERFLOW: size now holds the needed length.
        match unsafe { GetAdaptersAddresses(AF_INET, GAA_FLAG_INCLUDE_GATEWAYS, None, Some(p), &mut size) } {
            0 => break,
            111 => continue,
            _ => return Vec::new(),
        }
    }
    let wide = |p: w62::core::PWSTR| if p.is_null() { String::new() } else { unsafe { p.to_string().unwrap_or_default() } };
    let mut out = Vec::new();
    let mut a = buf.as_ptr() as *const IP_ADAPTER_ADDRESSES_LH;
    // SAFETY: Windows filled buf with a linked list of adapters; every pointer below is read inside buf's lifetime.
    while let Some(ad) = unsafe { a.as_ref() } {
        let mut u = ad.FirstUnicastAddress as *const w62::Win32::NetworkManagement::IpHelper::IP_ADAPTER_UNICAST_ADDRESS_LH;
        while let Some(ua) = unsafe { u.as_ref() } {
            let sa = ua.Address.lpSockaddr as *const u8;
            // sockaddr_in: family (2 bytes), port (2 bytes), IPv4 address (4 bytes).
            if !sa.is_null() && unsafe { u16::from_ne_bytes([*sa, *sa.add(1)]) } == AF_INET as u16 {
                let b = unsafe { [*sa.add(4), *sa.add(5), *sa.add(6), *sa.add(7)] };
                out.push(Nic {
                    name: wide(ad.FriendlyName),
                    desc: wide(ad.Description),
                    kind: ad.IfType,
                    up: ad.OperStatus.0 == 1,
                    ip: Ipv4Addr::from(b),
                    gateway: !ad.FirstGatewayAddress.is_null(),
                });
            }
            u = ua.Next;
        }
        a = ad.Next;
    }
    pick(&out)
}

#[cfg(not(windows))]
pub fn adapters() -> Vec<Nic> {
    Vec::new()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn nic(desc: &str, kind: u32, ip: [u8; 4], gw: bool) -> Nic {
        Nic { name: "Wi-Fi".into(), desc: desc.into(), kind, up: true, ip: Ipv4Addr::from(ip), gateway: gw }
    }

    #[test]
    fn keeps_home_wifi_and_ethernet_only() {
        let wifi = nic("Intel(R) Wi-Fi 6 AX201 160MHz", 71, [192, 168, 1, 20], true);
        let eth = nic("Realtek PCIe GbE Family Controller", 6, [10, 0, 0, 5], true);
        let all = vec![
            wifi.clone(),
            eth.clone(),
            nic("Hyper-V Virtual Ethernet Adapter", 6, [172, 20, 0, 1], true),
            nic("vEthernet (WSL)", 6, [172, 24, 0, 1], true),
            nic("VMware Virtual Ethernet Adapter for VMnet8", 6, [192, 168, 80, 1], true),
            nic("VirtualBox Host-Only Ethernet Adapter", 6, [192, 168, 56, 1], true),
            nic("TAP-Windows Adapter V9", 6, [10, 8, 0, 2], true),
            nic("Mullvad VPN", 6, [10, 64, 0, 3], true),
            nic("Tailscale Tunnel", 6, [100, 100, 1, 1], true),
            nic("Realtek PCIe GbE Family Controller", 6, [169, 254, 3, 4], true),
            nic("Realtek PCIe GbE Family Controller", 6, [100, 64, 1, 1], true),
            nic("Realtek PCIe GbE Family Controller", 6, [8, 8, 8, 8], true),
            nic("Realtek PCIe GbE Family Controller", 6, [192, 168, 1, 99], false),
            nic("Software Loopback Interface 1", 24, [127, 0, 0, 1], true),
            Nic { up: false, ..nic("Intel(R) Wi-Fi 6 AX201", 71, [192, 168, 7, 7], true) },
        ];
        assert_eq!(pick(&all), vec![wifi, eth]);
    }

    #[test]
    fn private_ranges() {
        for (ip, ok) in [([10, 1, 2, 3], true), ([172, 16, 0, 1], true), ([172, 31, 9, 9], true), ([172, 32, 0, 1], false), ([192, 168, 0, 1], true), ([169, 254, 1, 1], false), ([100, 64, 0, 1], false), ([8, 8, 8, 8], false)] {
            assert_eq!(private(Ipv4Addr::from(ip)), ok, "{ip:?}");
        }
    }

    #[test]
    fn same_address_listed_once() {
        let a = nic("Intel(R) Wi-Fi 6", 71, [192, 168, 1, 2], true);
        assert_eq!(pick(&[a.clone(), a]).len(), 1);
    }

    #[test]
    #[ignore = "reads this PC's adapters; run by hand"]
    fn this_pc() {
        eprintln!("{:?}", adapters());
    }
}
