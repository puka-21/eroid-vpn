use super::*;
use std::{
    fs,
    io::{Read, Write},
    path::Path,
    ptr::{null, null_mut},
};
use windows_sys::Win32::{Foundation::LocalFree, Security::Cryptography::*};

// Only the signed-in user's DPAPI scope can open the encrypted cache.
fn protect(input: &[u8], seal: bool) -> Result<Vec<u8>, ()> {
    let data = CRYPT_INTEGER_BLOB {
        cbData: input.len().try_into().map_err(|_| ())?,
        pbData: input.as_ptr().cast_mut(),
    };
    let mut output = CRYPT_INTEGER_BLOB {
        cbData: 0,
        pbData: null_mut(),
    };
    unsafe {
        let ok = if seal {
            CryptProtectData(
                &data,
                null(),
                null(),
                null(),
                null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut output,
            )
        } else {
            CryptUnprotectData(
                &data,
                null_mut(),
                null(),
                null(),
                null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut output,
            )
        };
        if ok == 0 || output.pbData.is_null() {
            return Err(());
        }
        let bytes = std::slice::from_raw_parts_mut(output.pbData, output.cbData as usize);
        let result = bytes.to_vec();
        bytes.fill(0);
        LocalFree(output.pbData.cast());
        Ok(result)
    }
}

pub(super) fn save(path: &Path, settings: &AppSettings) -> Result<(), ()> {
    let body = serde_json::to_vec(settings).map_err(|_| ())?;
    if body.len() > 32 * 1024 * 1024 {
        return Err(());
    }
    let sealed = protect(&body, true)?;
    let mut file = tempfile::NamedTempFile::new_in(path.parent().ok_or(())?).map_err(|_| ())?;
    file.write_all(&sealed).map_err(|_| ())?;
    file.as_file().sync_all().map_err(|_| ())?;
    file.persist(path).map_err(|_| ())?;
    Ok(())
}
pub(super) fn load(path: &Path) -> Result<AppSettings, ()> {
    if !path.exists() {
        return Ok(AppSettings::default());
    }
    let mut data = Vec::new();
    fs::File::open(path)
        .map_err(|_| ())?
        .take(34 * 1024 * 1024)
        .read_to_end(&mut data)
        .map_err(|_| ())?;
    serde_json::from_slice(&protect(&data, false)?).map_err(|_| ())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn protected_cache_rejects_corruption() {
        let data = b"local-test-secret";
        let mut sealed = protect(data, true).unwrap();
        assert!(!sealed.windows(data.len()).any(|v| v == data));
        assert_eq!(protect(&sealed, false).unwrap(), data);
        sealed[0] ^= 1;
        assert!(protect(&sealed, false).is_err());
    }
}
