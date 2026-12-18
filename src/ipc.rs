//! Length-prefixed JSON framing over asynchronous streams.

use serde::Serialize;
use serde::de::DeserializeOwned;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};

use crate::error::LugtermError;

/// Maximum accepted frame size (16 MiB).
pub const MAX_FRAME_SIZE: usize = 16 * 1024 * 1024;

/// Writes a length-prefixed JSON frame.
pub async fn write_frame<W, T>(writer: &mut W, message: &T) -> Result<(), LugtermError>
where
    W: AsyncWrite + Unpin,
    T: Serialize,
{
    let payload = serde_json::to_vec(message)?;
    if payload.is_empty() || payload.len() > MAX_FRAME_SIZE {
        return Err(LugtermError::InvalidInput(format!(
            "IPC frame size {} is out of range",
            payload.len()
        )));
    }
    let length = u32::try_from(payload.len())
        .map_err(|_| LugtermError::InvalidInput("IPC frame is too large".to_owned()))?;
    writer.write_all(&length.to_be_bytes()).await?;
    writer.write_all(&payload).await?;
    writer.flush().await?;
    Ok(())
}

/// Reads a length-prefixed JSON frame; returns `Ok(None)` on clean EOF.
pub async fn read_frame<R, T>(reader: &mut R) -> Result<Option<T>, LugtermError>
where
    R: AsyncRead + Unpin,
    T: DeserializeOwned,
{
    let mut length_buf = [0u8; 4];
    match reader.read_exact(&mut length_buf).await {
        Ok(_) => {}
        Err(err) if err.kind() == std::io::ErrorKind::UnexpectedEof => return Ok(None),
        Err(err) if err.kind() == std::io::ErrorKind::ConnectionReset => return Ok(None),
        Err(err) => return Err(err.into()),
    }
    let length = u32::from_be_bytes(length_buf) as usize;
    if length == 0 || length > MAX_FRAME_SIZE {
        return Err(LugtermError::InvalidInput(format!(
            "invalid IPC frame length {length}"
        )));
    }
    let mut payload = vec![0u8; length];
    match reader.read_exact(&mut payload).await {
        Ok(_) => {}
        Err(err) if err.kind() == std::io::ErrorKind::UnexpectedEof => return Ok(None),
        Err(err) => return Err(err.into()),
    }
    let message = serde_json::from_slice(&payload)?;
    Ok(Some(message))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    #[tokio::test]
    async fn frame_round_trip() {
        let mut buffer = Vec::new();
        write_frame(&mut buffer, &"hello".to_owned()).await.unwrap();
        let mut cursor = Cursor::new(buffer);
        let value: Option<String> = read_frame(&mut cursor).await.unwrap();
        assert_eq!(value.as_deref(), Some("hello"));
        let eof: Option<String> = read_frame(&mut cursor).await.unwrap();
        assert!(eof.is_none());
    }

    #[tokio::test]
    async fn rejects_oversized_frames() {
        let mut buffer = Vec::new();
        buffer.extend_from_slice(&u32::MAX.to_be_bytes());
        let mut cursor = Cursor::new(buffer);
        let result: Result<Option<String>, _> = read_frame(&mut cursor).await;
        assert!(result.is_err());
    }
}
