//! 長度前綴（Length-Prefixed）IPC 封包編解碼模組。
//!
//! 每個封包由 4 位元組小端序（Little-Endian）`u32` 長度標頭與對應長度的
//! UTF-8 JSON 內容組成，單一封包上限為 1 MiB 以避免畸形封包耗盡記憶體。

use serde::{de::DeserializeOwned, Serialize};
use std::io::{self, Read, Write};

/// 單一 IPC 封包允許的最大位元組數（1 MiB）。
pub const MAX_FRAME_BYTES: usize = 1024 * 1024;

/// 從位元組串流讀取一個長度前綴 JSON 封包；若對端正常關閉則回傳 `Ok(None)`。
pub fn read_frame<R: Read, T: DeserializeOwned>(reader: &mut R) -> io::Result<Option<T>> {
    let mut header = [0u8; 4];
    match reader.read_exact(&mut header) {
        Ok(()) => {}
        Err(err) if err.kind() == io::ErrorKind::UnexpectedEof => return Ok(None),
        Err(err) => return Err(err),
    }

    let length = u32::from_le_bytes(header) as usize;
    if length == 0 || length > MAX_FRAME_BYTES {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!("IPC 封包長度不合法：{length}"),
        ));
    }

    let mut payload = vec![0u8; length];
    reader.read_exact(&mut payload)?;
    let message = serde_json::from_slice(&payload)
        .map_err(|err| io::Error::new(io::ErrorKind::InvalidData, err))?;
    Ok(Some(message))
}

/// 將可序列化訊息以長度前綴格式寫入串流並立即沖刷。
pub fn write_frame<W: Write, T: Serialize>(writer: &mut W, value: &T) -> io::Result<()> {
    let payload =
        serde_json::to_vec(value).map_err(|err| io::Error::new(io::ErrorKind::InvalidData, err))?;
    if payload.is_empty() || payload.len() > MAX_FRAME_BYTES {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!("IPC 封包超出大小上限：{}", payload.len()),
        ));
    }
    let header = (payload.len() as u32).to_le_bytes();
    writer.write_all(&header)?;
    writer.write_all(&payload)?;
    writer.flush()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::protocol::{HostRequest, HostResponse};
    use std::io::Cursor;

    #[test]
    fn round_trips_length_prefixed_frames() {
        let mut buffer = Vec::new();
        let req = HostRequest::Ping;
        write_frame(&mut buffer, &req).unwrap();

        let mut cursor = Cursor::new(buffer);
        let decoded: Option<HostRequest> = read_frame(&mut cursor).unwrap();
        assert!(matches!(decoded, Some(HostRequest::Ping)));
        assert!(read_frame::<_, HostRequest>(&mut cursor).unwrap().is_none());
    }

    #[test]
    fn rejects_oversized_or_empty_frames() {
        let mut zero = Cursor::new(0u32.to_le_bytes());
        assert!(read_frame::<_, HostResponse>(&mut zero).is_err());

        let mut huge = Cursor::new(((MAX_FRAME_BYTES + 1) as u32).to_le_bytes());
        assert!(read_frame::<_, HostResponse>(&mut huge).is_err());
    }
}
