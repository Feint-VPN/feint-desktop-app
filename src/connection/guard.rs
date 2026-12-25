//! An opt-in, session-scoped VPN kill switch. Install both families in one
//! transaction after the verified TUN is ready. The UI worker owns the WFP
//! handle, independently of sing-box and Xray.
use crate::profiles::feed::Result;
use std::{
    net::SocketAddr,
    ptr::{null, null_mut},
};
use windows_sys::{
    Win32::{
        Foundation::HANDLE,
        NetworkManagement::{
            IpHelper::{
                ConvertInterfaceAliasToLuid, GetUnicastIpAddressEntry, MIB_UNICASTIPADDRESS_ROW,
            },
            WindowsFilteringPlatform::*,
        },
        Networking::WinSock::{AF_INET, IN_ADDR, IN_ADDR_0, SOCKADDR_IN, SOCKADDR_INET},
        System::Rpc::RPC_C_AUTHN_WINNT,
    },
    core::{GUID, w},
};
const FAILED: &str = "Kill Switch не включён. Проверьте права и службу BFE.";
use super::engine::TUN_IP;

fn interface() -> Result<u64> {
    let mut row = MIB_UNICASTIPADDRESS_ROW {
        Address: SOCKADDR_INET {
            Ipv4: SOCKADDR_IN {
                sin_family: AF_INET,
                sin_addr: IN_ADDR {
                    S_un: IN_ADDR_0 {
                        S_addr: u32::from_ne_bytes(TUN_IP.octets()),
                    },
                },
                ..Default::default()
            },
        },
        ..Default::default()
    };
    // SAFETY: Windows fills the LUID, then checks the exact address on it.
    unsafe {
        if ConvertInterfaceAliasToLuid(w!("Feint"), &mut row.InterfaceLuid) != 0
            || GetUnicastIpAddressEntry(&mut row) != 0
            || row.InterfaceLuid.Value == 0
        {
            return Err("Kill Switch не нашёл интерфейс Feint.");
        }
        Ok(row.InterfaceLuid.Value)
    }
}

pub(super) struct Guard {
    engine: HANDLE,
    luid: u64,
}
impl Drop for Guard {
    fn drop(&mut self) {
        // SAFETY: only this owner closes the dynamic session. Closing also
        // aborts any uncommitted transaction after a failed installation.
        unsafe {
            FwpmEngineClose0(self.engine);
        }
    }
}
fn check(status: u32) -> Result<()> {
    if status == 0 { Ok(()) } else { Err(FAILED) }
}
fn display() -> FWPM_DISPLAY_DATA0 {
    FWPM_DISPLAY_DATA0 {
        name: w!("Feint VPN Kill Switch").cast_mut(),
        description: null_mut(),
    }
}
impl Guard {
    pub(super) fn tunnel_present(&self) -> bool {
        interface() == Ok(self.luid)
    }
    pub(super) fn arm(peer: SocketAddr) -> Result<Self> {
        let mut luid = interface()?;
        let session = FWPM_SESSION0 {
            flags: FWPM_SESSION_FLAG_DYNAMIC,
            txnWaitTimeoutInMSec: 3000,
            displayData: display(),
            ..Default::default()
        };
        let mut handle = null_mut();
        let sub = FWPM_SUBLAYER0 {
            subLayerKey: GUID::from_u128(uuid::Uuid::new_v4().as_u128()),
            displayData: display(),
            weight: 0x7100,
            ..Default::default()
        };
        // SAFETY: local BFE, current process credentials. Each synchronous
        // Fwpm call copies its inputs while all referenced data is live.
        unsafe {
            check(FwpmEngineOpen0(
                null(),
                RPC_C_AUTHN_WINNT,
                null(),
                &session,
                &mut handle,
            ))?;
            let guard = Self {
                engine: handle,
                luid,
            };
            check(FwpmTransactionBegin0(handle, 0))?;
            check(FwpmSubLayerAdd0(handle, &sub, null_mut()))?;
            filters(peer, &mut luid, |family, permit, conditions| {
                let mut filter = FWPM_FILTER0 {
                    displayData: display(),
                    layerKey: if family {
                        FWPM_LAYER_OUTBOUND_TRANSPORT_V6
                    } else {
                        FWPM_LAYER_OUTBOUND_TRANSPORT_V4
                    },
                    subLayerKey: sub.subLayerKey,
                    weight: FWP_VALUE0 {
                        r#type: FWP_UINT8,
                        Anonymous: FWP_VALUE0_0 {
                            uint8: if permit { 15 } else { 0 },
                        },
                    },
                    numFilterConditions: conditions.len() as u32,
                    filterCondition: if conditions.is_empty() {
                        null_mut()
                    } else {
                        conditions.as_mut_ptr()
                    },
                    ..Default::default()
                };
                filter.action.r#type = if permit {
                    FWP_ACTION_PERMIT
                } else {
                    FWP_ACTION_BLOCK
                };
                check(FwpmFilterAdd0(handle, &filter, null_mut(), null_mut()))
            })?;
            check(FwpmTransactionCommit0(handle))?;
            Ok(guard)
        }
    }
}

type Condition = FWPM_FILTER_CONDITION0;
fn equals(key: GUID, kind: FWP_DATA_TYPE, value: FWP_CONDITION_VALUE0_0) -> Condition {
    Condition {
        fieldKey: key,
        matchType: FWP_MATCH_EQUAL,
        conditionValue: FWP_CONDITION_VALUE0 {
            r#type: kind,
            Anonymous: value,
        },
    }
}
fn port(key: GUID, value: u16) -> Condition {
    equals(key, FWP_UINT16, FWP_CONDITION_VALUE0_0 { uint16: value })
}
fn protocol(value: u8) -> Condition {
    equals(
        FWPM_CONDITION_IP_PROTOCOL,
        FWP_UINT8,
        FWP_CONDITION_VALUE0_0 { uint8: value },
    )
}
fn filters(
    peer: SocketAddr,
    luid: &mut u64,
    mut add: impl FnMut(bool, bool, &mut [Condition]) -> Result<()>,
) -> Result<()> {
    let mut local = equals(
        FWPM_CONDITION_FLAGS,
        FWP_UINT32,
        FWP_CONDITION_VALUE0_0 {
            uint32: FWP_CONDITION_FLAG_IS_LOOPBACK,
        },
    );
    local.matchType = FWP_MATCH_FLAGS_ALL_SET;
    let tunnel = equals(
        FWPM_CONDITION_IP_LOCAL_INTERFACE,
        FWP_UINT64,
        FWP_CONDITION_VALUE0_0 { uint64: luid },
    );
    let mut bytes;
    let addr = match peer.ip() {
        std::net::IpAddr::V4(ip) => equals(
            FWPM_CONDITION_IP_REMOTE_ADDRESS,
            FWP_UINT32,
            FWP_CONDITION_VALUE0_0 {
                uint32: u32::from(ip),
            },
        ),
        std::net::IpAddr::V6(ip) => {
            bytes = FWP_BYTE_ARRAY16 {
                byteArray16: ip.octets(),
            };
            equals(
                FWPM_CONDITION_IP_REMOTE_ADDRESS,
                FWP_BYTE_ARRAY16_TYPE,
                FWP_CONDITION_VALUE0_0 {
                    byteArray16: &mut bytes,
                },
            )
        }
    };
    for v6 in [false, true] {
        add(v6, true, &mut [local])?;
        add(v6, true, &mut [tunnel])?;
        if v6 == peer.is_ipv6() {
            for ip_protocol in [6, 17] {
                add(
                    v6,
                    true,
                    &mut [
                        protocol(ip_protocol),
                        addr,
                        port(FWPM_CONDITION_IP_REMOTE_PORT, peer.port()),
                    ],
                )?;
            }
        }
        // Keep DHCP and IPv6 neighbor/router discovery working. For ICMP
        // the local port condition carries the message type.
        let (client, server) = if v6 { (546, 547) } else { (68, 67) };
        add(
            v6,
            true,
            &mut [
                protocol(17),
                port(FWPM_CONDITION_IP_LOCAL_PORT, client),
                port(FWPM_CONDITION_IP_REMOTE_PORT, server),
            ],
        )?;
        if v6 {
            for kind in [133, 135, 136] {
                add(
                    true,
                    true,
                    &mut [protocol(58), port(FWPM_CONDITION_IP_LOCAL_PORT, kind)],
                )?;
            }
        }
        add(v6, false, &mut [])?;
    }
    Ok(())
}

#[test]
fn two_default_blocks_and_one_pinned_peer() {
    for peer in ["192.0.2.1:443", "[2001:db8::1]:443"] {
        let mut blocks = Vec::new();
        let mut endpoints = 0;
        let peer: SocketAddr = peer.parse().unwrap();
        filters(peer, &mut 7, |v6, allow, conditions| {
            assert_eq!(allow, !conditions.is_empty());
            if !allow {
                blocks.push(v6);
            }
            if conditions
                .iter()
                .any(|c| c.fieldKey.data1 == FWPM_CONDITION_IP_REMOTE_ADDRESS.data1)
            {
                assert_eq!(v6, peer.is_ipv6());
                assert_eq!(conditions.len(), 3);
                endpoints += 1;
            }
            Ok(())
        })
        .unwrap();
        assert_eq!(blocks, [false, true]);
        assert_eq!(endpoints, 2);
    }
}
