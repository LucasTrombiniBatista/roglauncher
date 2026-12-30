//! Leituras e ajustes do aparelho pelas APIs normais do Windows, sem administrador.
//! TDP, ventoinha e RGB ficam com o Armoury Crate.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Battery {
    pub percent: Option<u8>,
    pub charging: bool,
    /// Tempo restante estimado, quando o Windows informa.
    pub minutes_left: Option<u32>,
}

impl Battery {
    pub fn label(&self) -> String {
        let Some(p) = self.percent else {
            return "sem bateria".into();
        };
        let mut s = format!("{p}%");
        if self.charging {
            s.push_str(" · carregando");
        } else if let Some(m) = self.minutes_left {
            s.push_str(&format!(" · {} h {:02}", m / 60, m % 60));
        }
        s
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Display {
    pub width: u32,
    pub height: u32,
    pub hz: u32,
}

/// Passo de 0 a 100, sem sair do intervalo.
pub fn step_percent(current: u8, delta: i32) -> u8 {
    (current as i32 + delta).clamp(0, 100) as u8
}

#[cfg(windows)]
mod imp {
    use super::{Battery, Display};
    use windows::core::{BSTR, PCWSTR};
    use windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume;
    use windows::Win32::Media::Audio::{
        eConsole, eRender, IMMDeviceEnumerator, MMDeviceEnumerator,
    };
    use windows::Win32::System::Com::{
        CoCreateInstance, CoInitializeEx, CoInitializeSecurity, CoSetProxyBlanket, CLSCTX_ALL,
        CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, EOAC_NONE, RPC_C_AUTHN_LEVEL_CALL,
        RPC_C_AUTHN_LEVEL_DEFAULT, RPC_C_IMP_LEVEL_IMPERSONATE,
    };
    use windows::Win32::System::Variant::VARIANT;
    use windows::Win32::System::Wmi::{
        IWbemClassObject, IWbemLocator, IWbemServices, WbemLocator, WBEM_FLAG_FORWARD_ONLY,
        WBEM_FLAG_RETURN_IMMEDIATELY, WBEM_INFINITE,
    };
    use windows_sys::Win32::Graphics::Gdi::{
        EnumDisplaySettingsW, DEVMODEW, ENUM_CURRENT_SETTINGS,
    };
    use windows_sys::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;
    use windows_sys::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};

    fn com() {
        unsafe {
            // Já iniciado na thread da interface: o erro "modo diferente" pode ser ignorado.
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        }
    }

    pub fn battery() -> Battery {
        let mut s: SYSTEM_POWER_STATUS = unsafe { std::mem::zeroed() };
        if unsafe { GetSystemPowerStatus(&mut s) } == 0
            || s.BatteryLifePercent == 255
            || s.BatteryFlag & 128 != 0
        {
            return Battery {
                percent: None,
                charging: false,
                minutes_left: None,
            };
        }
        Battery {
            percent: Some(s.BatteryLifePercent),
            charging: s.ACLineStatus == 1,
            minutes_left: (s.BatteryLifeTime != u32::MAX).then_some(s.BatteryLifeTime / 60),
        }
    }

    pub fn display() -> Option<Display> {
        let mut dm: DEVMODEW = unsafe { std::mem::zeroed() };
        dm.dmSize = std::mem::size_of::<DEVMODEW>() as u16;
        if unsafe { EnumDisplaySettingsW(std::ptr::null(), ENUM_CURRENT_SETTINGS, &mut dm) } == 0 {
            return None;
        }
        Some(Display {
            width: dm.dmPelsWidth,
            height: dm.dmPelsHeight,
            hz: dm.dmDisplayFrequency,
        })
    }

    pub fn free_disk_gb(root: &str) -> Option<u64> {
        let w: Vec<u16> = root.encode_utf16().chain(Some(0)).collect();
        let mut free = 0u64;
        let ok = unsafe {
            GetDiskFreeSpaceExW(
                w.as_ptr(),
                &mut free,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            )
        };
        (ok != 0).then_some(free / 1_000_000_000)
    }

    fn endpoint() -> windows::core::Result<IAudioEndpointVolume> {
        com();
        unsafe {
            let e: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
            let dev = e.GetDefaultAudioEndpoint(eRender, eConsole)?;
            dev.Activate(CLSCTX_ALL, None)
        }
    }

    pub fn volume() -> Option<u8> {
        let v = endpoint().ok()?;
        let level = unsafe { v.GetMasterVolumeLevelScalar() }.ok()?;
        Some((level * 100.0).round() as u8)
    }

    pub fn set_volume(percent: u8) -> anyhow::Result<()> {
        let v = endpoint()?;
        unsafe {
            v.SetMasterVolumeLevelScalar(percent.min(100) as f32 / 100.0, std::ptr::null())?;
            if percent > 0 {
                v.SetMute(false, std::ptr::null())?;
            }
        }
        Ok(())
    }

    fn wmi() -> windows::core::Result<IWbemServices> {
        com();
        unsafe {
            let _ = CoInitializeSecurity(
                None,
                -1,
                None,
                None,
                RPC_C_AUTHN_LEVEL_DEFAULT,
                RPC_C_IMP_LEVEL_IMPERSONATE,
                None,
                EOAC_NONE,
                None,
            );
            let loc: IWbemLocator = CoCreateInstance(&WbemLocator, None, CLSCTX_INPROC_SERVER)?;
            let svc = loc.ConnectServer(
                &BSTR::from("ROOT\\WMI"),
                &BSTR::new(),
                &BSTR::new(),
                &BSTR::new(),
                0,
                &BSTR::new(),
                None,
            )?;
            CoSetProxyBlanket(
                &svc,
                10, // RPC_C_AUTHN_WINNT
                0,  // RPC_C_AUTHZ_NONE
                PCWSTR::null(),
                RPC_C_AUTHN_LEVEL_CALL,
                RPC_C_IMP_LEVEL_IMPERSONATE,
                None,
                EOAC_NONE,
            )?;
            Ok(svc)
        }
    }

    fn first(svc: &IWbemServices, class: &str) -> windows::core::Result<Option<IWbemClassObject>> {
        unsafe {
            let q = svc.ExecQuery(
                &BSTR::from("WQL"),
                &BSTR::from(format!("SELECT * FROM {class}")),
                WBEM_FLAG_FORWARD_ONLY | WBEM_FLAG_RETURN_IMMEDIATELY,
                None,
            )?;
            let mut row = [None; 1];
            let mut got = 0u32;
            let _ = q.Next(WBEM_INFINITE, &mut row, &mut got);
            Ok(if got == 1 { row[0].take() } else { None })
        }
    }

    /// Brilho da tela interna (0 a 100). Monitores externos não respondem por aqui.
    pub fn brightness() -> Option<u8> {
        let svc = wmi().ok()?;
        let obj = first(&svc, "WmiMonitorBrightness").ok()??;
        let mut v = VARIANT::default();
        unsafe {
            obj.Get(
                windows::core::w!("CurrentBrightness"),
                0,
                &mut v,
                None,
                None,
            )
        }
        .ok()?;
        u32::try_from(&v).ok().map(|b| b.min(100) as u8)
    }

    pub fn set_brightness(percent: u8) -> anyhow::Result<()> {
        let svc = wmi()?;
        let inst = first(&svc, "WmiMonitorBrightnessMethods")?
            .ok_or_else(|| anyhow::anyhow!("Esta tela não aceita ajuste de brilho"))?;
        unsafe {
            let mut path = VARIANT::default();
            inst.Get(windows::core::w!("__PATH"), 0, &mut path, None, None)?;
            let path = BSTR::from(path.to_string());
            let mut class = None;
            svc.GetObject(
                &BSTR::from("WmiMonitorBrightnessMethods"),
                Default::default(),
                None,
                Some(&mut class),
                None,
            )?;
            let class: IWbemClassObject =
                class.ok_or_else(|| anyhow::anyhow!("WMI sem a classe de brilho"))?;
            let mut in_def = None;
            class.GetMethod(
                windows::core::w!("WmiSetBrightness"),
                0,
                &mut in_def,
                std::ptr::null_mut(),
            )?;
            let in_def: IWbemClassObject =
                in_def.ok_or_else(|| anyhow::anyhow!("WMI sem o método de brilho"))?;
            let args = in_def.SpawnInstance(0)?;
            args.Put(windows::core::w!("Timeout"), 0, &VARIANT::from(0u32), 0)?;
            args.Put(
                windows::core::w!("Brightness"),
                0,
                &VARIANT::from(percent.min(100) as u32),
                0,
            )?;
            svc.ExecMethod(
                &path,
                &BSTR::from("WmiSetBrightness"),
                Default::default(),
                None,
                &args,
                None,
                None,
            )?;
        }
        Ok(())
    }

    /// Liga o privilégio de desligar no processo (todo usuário comum o tem, desligado).
    fn enable_shutdown_privilege() -> anyhow::Result<()> {
        use windows_sys::Win32::Foundation::{CloseHandle, LUID};
        use windows_sys::Win32::Security::{
            AdjustTokenPrivileges, LookupPrivilegeValueW, LUID_AND_ATTRIBUTES,
            SE_PRIVILEGE_ENABLED, TOKEN_ADJUST_PRIVILEGES, TOKEN_PRIVILEGES, TOKEN_QUERY,
        };
        use windows_sys::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};
        let name: Vec<u16> = "SeShutdownPrivilege\0".encode_utf16().collect();
        unsafe {
            let mut token = std::ptr::null_mut();
            if OpenProcessToken(
                GetCurrentProcess(),
                TOKEN_ADJUST_PRIVILEGES | TOKEN_QUERY,
                &mut token,
            ) == 0
            {
                anyhow::bail!("Sem permissão para desligar");
            }
            let mut luid = LUID {
                LowPart: 0,
                HighPart: 0,
            };
            LookupPrivilegeValueW(std::ptr::null(), name.as_ptr(), &mut luid);
            let tp = TOKEN_PRIVILEGES {
                PrivilegeCount: 1,
                Privileges: [LUID_AND_ATTRIBUTES {
                    Luid: luid,
                    Attributes: SE_PRIVILEGE_ENABLED,
                }],
            };
            AdjustTokenPrivileges(token, 0, &tp, 0, std::ptr::null_mut(), std::ptr::null_mut());
            CloseHandle(token);
        }
        Ok(())
    }

    pub fn suspend() -> anyhow::Result<()> {
        enable_shutdown_privilege()?;
        if unsafe { windows_sys::Win32::System::Power::SetSuspendState(0, 0, 0) } == 0 {
            anyhow::bail!("O Windows não deixou suspender agora");
        }
        Ok(())
    }

    pub fn shutdown() -> anyhow::Result<()> {
        use windows_sys::Win32::System::Shutdown::{
            ExitWindowsEx, EWX_POWEROFF, EWX_SHUTDOWN, SHTDN_REASON_FLAG_PLANNED,
        };
        enable_shutdown_privilege()?;
        if unsafe { ExitWindowsEx(EWX_SHUTDOWN | EWX_POWEROFF, SHTDN_REASON_FLAG_PLANNED) } == 0 {
            anyhow::bail!("O Windows não deixou desligar agora");
        }
        Ok(())
    }
}

#[cfg(windows)]
pub use imp::{
    battery, brightness, display, free_disk_gb, set_brightness, set_volume, shutdown, suspend,
    volume,
};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn steps_clamp() {
        assert_eq!(step_percent(98, 5), 100);
        assert_eq!(step_percent(3, -5), 0);
        assert_eq!(step_percent(50, 10), 60);
    }

    #[test]
    fn battery_label() {
        let b = Battery {
            percent: Some(78),
            charging: false,
            minutes_left: Some(130),
        };
        assert_eq!(b.label(), "78% · 2 h 10");
        let c = Battery {
            percent: Some(40),
            charging: true,
            minutes_left: None,
        };
        assert_eq!(c.label(), "40% · carregando");
        assert_eq!(
            Battery {
                percent: None,
                charging: false,
                minutes_left: None
            }
            .label(),
            "sem bateria"
        );
    }

    #[cfg(windows)]
    #[test]
    fn reads_do_not_crash() {
        let _ = battery();
        let _ = volume();
        let _ = display();
        assert!(free_disk_gb("C:\\").is_some());
    }
}
