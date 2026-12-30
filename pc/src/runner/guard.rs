//! Volatile, opt-in outbound filters for full-device TUN sessions.
//! Keep this handle in the GUI process, independent of the sing-box child.
use std::{
    os::windows::ffi::OsStrExt,
    path::Path,
    ptr::{null, null_mut},
};
use windows_sys::Win32::{
    Foundation::HANDLE,
    NetworkManagement::{
        IpHelper::ConvertInterfaceAliasToLuid, Ndis::NET_LUID_LH, WindowsFilteringPlatform::*,
    },
    System::Rpc::RPC_C_AUTHN_WINNT,
};

pub(super) struct Guard(HANDLE);
impl Drop for Guard {
    fn drop(&mut self) {
        // The dynamic session owns only these two filters. Closing its handle
        // also rolls back any transaction interrupted before commit.
        unsafe {
            FwpmEngineClose0(self.0);
        }
    }
}

struct Application(*mut FWP_BYTE_BLOB);
impl Drop for Application {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe {
                FwpmFreeMemory0((&mut self.0 as *mut *mut FWP_BYTE_BLOB).cast());
            }
        }
    }
}

fn ok(code: u32) -> Result<(), String> {
    if code == 0 {
        Ok(())
    } else {
        Err(crate::i18n::message(
            "Не удалось включить блокировку Windows (0x{0}). Запуск VPN отменён.",
            &[format!("{:08X}", code)],
        ))
    }
}
impl Guard {
    pub(super) fn enable(core: &Path) -> Result<Self, String> {
        let mut luid = NET_LUID_LH { Value: 0 };
        let name: Vec<u16> = "singbox-tun".encode_utf16().chain(Some(0)).collect();
        unsafe {
            ok(ConvertInterfaceAliasToLuid(name.as_ptr(), &mut luid))?;
            let guard = Self::stage(core, luid.Value)?;
            ok(FwpmTransactionCommit0(guard.0))?;
            Ok(guard)
        }
    }

    // No filter is active before the explicit commit above.
    fn stage(core: &Path, mut interface: u64) -> Result<Self, String> {
        let file: Vec<u16> = core.as_os_str().encode_wide().chain(Some(0)).collect();
        let mut label: Vec<u16> = "EROID VPN - Full TUN"
            .encode_utf16()
            .chain(Some(0))
            .collect();
        unsafe {
            let mut session: FWPM_SESSION0 = std::mem::zeroed();
            session.flags = FWPM_SESSION_FLAG_DYNAMIC;
            session.txnWaitTimeoutInMSec = 2500;
            session.displayData.name = label.as_mut_ptr();
            let mut handle = null_mut();
            ok(FwpmEngineOpen0(
                null(),
                RPC_C_AUTHN_WINNT,
                null(),
                &session,
                &mut handle,
            ))?;
            let guard = Self(handle);
            let mut app = Application(null_mut());
            ok(FwpmGetAppIdFromFileName0(file.as_ptr(), &mut app.0))?;
            // Apply both IP families atomically. The core must be able to
            // reach its endpoint outside TUN. Local IPC stays available.
            let mut conditions = [
                FWPM_FILTER_CONDITION0 {
                    fieldKey: FWPM_CONDITION_FLAGS,
                    matchType: FWP_MATCH_FLAGS_NONE_SET,
                    conditionValue: FWP_CONDITION_VALUE0 {
                        r#type: FWP_UINT32,
                        Anonymous: FWP_CONDITION_VALUE0_0 {
                            uint32: FWP_CONDITION_FLAG_IS_LOOPBACK,
                        },
                    },
                },
                FWPM_FILTER_CONDITION0 {
                    fieldKey: FWPM_CONDITION_IP_LOCAL_INTERFACE,
                    matchType: FWP_MATCH_NOT_EQUAL,
                    conditionValue: FWP_CONDITION_VALUE0 {
                        r#type: FWP_UINT64,
                        Anonymous: FWP_CONDITION_VALUE0_0 {
                            uint64: &mut interface,
                        },
                    },
                },
                FWPM_FILTER_CONDITION0 {
                    fieldKey: FWPM_CONDITION_ALE_APP_ID,
                    matchType: FWP_MATCH_NOT_EQUAL,
                    conditionValue: FWP_CONDITION_VALUE0 {
                        r#type: FWP_BYTE_BLOB_TYPE,
                        Anonymous: FWP_CONDITION_VALUE0_0 { byteBlob: app.0 },
                    },
                },
            ];
            ok(FwpmTransactionBegin0(handle, 0))?;
            for layer in [
                FWPM_LAYER_ALE_AUTH_CONNECT_V4,
                FWPM_LAYER_ALE_AUTH_CONNECT_V6,
            ] {
                let mut filter: FWPM_FILTER0 = std::mem::zeroed();
                filter.displayData.name = label.as_mut_ptr();
                filter.layerKey = layer;
                filter.subLayerKey = FWPM_SUBLAYER_UNIVERSAL;
                filter.action.r#type = FWP_ACTION_BLOCK;
                filter.numFilterConditions = conditions.len() as u32;
                filter.filterCondition = conditions.as_mut_ptr();
                ok(FwpmFilterAdd0(handle, &filter, null_mut(), null_mut()))?;
            }
            Ok(guard)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn validate_uncommitted_filters() {
        if !super::super::is_admin() {
            return;
        }
        // Ask WFP to validate the conditions, but do not activate any rules.
        let guard = Guard::stage(&std::env::current_exe().unwrap(), 1).unwrap();
        unsafe {
            ok(FwpmTransactionAbort0(guard.0)).unwrap();
        }
    }
}
