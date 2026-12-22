//! Pure-Rust HTTP/2 cleartext (h2c) + protobuf wire client for the Android Emulator
//! `android.emulation.control.EmulatorController` gRPC service.
//!
//! Verified proto3 field definitions from AOSP `emulator_controller.proto`:
//! - `ImageFormat`: format=1 (PNG=0), width=3, height=4, display=5
//! - `Image`: format=1, width=2, height=3, image=4 (bytes)
//! - `Touch`: x=1, y=2, identifier=3, pressure=4 (>0 down/move, 0 up), touch_major=5, touch_minor=6
//! - `TouchEvent`: touches=1 (repeated Touch), display=2
//! - `KeyboardEvent`: codeType=1, keyCode=2, eventType=3 (keydown=0, keyup=1, keypress=2), key=4, text=5
//! - `GpsState`: passiveUpdate=1, latitude=2 (double), longitude=3 (double), altitude=6 (double)

use mipo_sidecar_rpc::RpcErr;
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::sync::Mutex;
use std::time::Duration;

const H2_PREFACE: &[u8] = b"PRI * HTTP/2.0\r\n\r\nSM\r\n\r\n";

const FRAME_DATA: u8 = 0x00;
const FRAME_HEADERS: u8 = 0x01;
const FRAME_RST_STREAM: u8 = 0x03;
const FRAME_SETTINGS: u8 = 0x04;
const FRAME_PING: u8 = 0x06;
const FRAME_GOAWAY: u8 = 0x07;
const FRAME_WINDOW_UPDATE: u8 = 0x08;

const FLAG_END_STREAM: u8 = 0x01;
const FLAG_ACK: u8 = 0x01;
const FLAG_END_HEADERS: u8 = 0x04;
const FLAG_PADDED: u8 = 0x08;
const FLAG_PRIORITY: u8 = 0x20;

#[derive(Debug, Clone)]
pub struct GrpcTouchPoint {
    pub x: i32,
    pub y: i32,
    pub identifier: i32,
    pub pressure: i32,
}

#[derive(Debug, Clone)]
pub struct GrpcScreenshot {
    pub png_bytes: Vec<u8>,
    pub width: u32,
    pub height: u32,
}

struct H2Connection {
    stream: TcpStream,
    next_stream_id: u32,
}

pub struct EmulatorGrpcClient {
    port: u16,
    token: String,
    conn: Mutex<Option<H2Connection>>,
}

impl EmulatorGrpcClient {
    pub fn new(port: u16, token: String) -> Self {
        Self {
            port,
            token,
            conn: Mutex::new(None),
        }
    }

    pub fn get_screenshot(&self, max_width: u32, max_height: u32) -> Result<GrpcScreenshot, RpcErr> {
        let mut req = Vec::with_capacity(16);
        // ImageFormat: format = 0 (PNG, omitted in proto3 default), width = 3, height = 4
        if max_width > 0 {
            pb_write_varint_field(&mut req, 3, max_width as u64);
        }
        if max_height > 0 {
            pb_write_varint_field(&mut req, 4, max_height as u64);
        }
        let resp = self.unary_call("/android.emulation.control.EmulatorController/getScreenshot", &req)?;
        decode_image_message(&resp)
    }

    pub fn send_touch(&self, touches: &[GrpcTouchPoint], display: i32) -> Result<(), RpcErr> {
        let req = encode_touch_event(touches, display);
        let _ = self.unary_call("/android.emulation.control.EmulatorController/sendTouch", &req)?;
        Ok(())
    }

    pub fn send_key(&self, key: &str, text: &str, event_type: i32) -> Result<(), RpcErr> {
        let req = encode_keyboard_event(key, text, event_type);
        let _ = self.unary_call("/android.emulation.control.EmulatorController/sendKey", &req)?;
        Ok(())
    }

    pub fn set_gps(&self, lat: f64, lon: f64, altitude: f64) -> Result<(), RpcErr> {
        let req = encode_gps_state(lat, lon, altitude);
        let _ = self.unary_call("/android.emulation.control.EmulatorController/setGps", &req)?;
        Ok(())
    }

    fn unary_call(&self, path: &str, proto_body: &[u8]) -> Result<Vec<u8>, RpcErr> {
        let mut guard = self
            .conn
            .lock()
            .map_err(|_| RpcErr::new("GRPC_LOCK", "gRPC 连接锁异常"))?;

        // Attempt once with existing connection, retry once on fresh connection if broken pipe/EOF.
        for attempt in 0..2 {
            if guard.is_none() {
                *guard = Some(open_h2_connection(self.port)?);
            }
            let conn = guard.as_mut().unwrap();
            match execute_h2_unary(conn, self.port, &self.token, path, proto_body) {
                Ok(data) => return Ok(data),
                Err(err) => {
                    *guard = None;
                    if attempt == 1 {
                        return Err(err);
                    }
                }
            }
        }
        Err(RpcErr::new("GRPC_FAILED", "gRPC 请求失败"))
    }
}

fn open_h2_connection(port: u16) -> Result<H2Connection, RpcErr> {
    let addr: SocketAddr = format!("127.0.0.1:{port}")
        .parse()
        .map_err(|e| RpcErr::new("GRPC_ADDR", format!("无效端口: {e}")))?;
    let mut stream = TcpStream::connect_timeout(&addr, Duration::from_millis(800))
        .map_err(|e| RpcErr::new("GRPC_CONNECT", format!("连接 Emulator gRPC (:{port}) 失败: {e}")))?;
    let _ = stream.set_nodelay(true);
    let _ = stream.set_read_timeout(Some(Duration::from_millis(2500)));
    let _ = stream.set_write_timeout(Some(Duration::from_millis(1500)));

    stream
        .write_all(H2_PREFACE)
        .map_err(|e| RpcErr::new("GRPC_WRITE", format!("写入 HTTP/2 前言失败: {e}")))?;

    // Empty client SETTINGS frame (header table=0 to keep HPACK decoding trivial)
    let settings_payload = [
        0x00, 0x01, 0x00, 0x00, 0x00, 0x00, // SETTINGS_HEADER_TABLE_SIZE = 0
        0x00, 0x04, 0x00, 0x40, 0x00, 0x00, // SETTINGS_INITIAL_WINDOW_SIZE = 4MiB
        0x00, 0x05, 0x00, 0x04, 0x00, 0x00, // SETTINGS_MAX_FRAME_SIZE = 256KiB
    ];
    write_h2_frame(&mut stream, FRAME_SETTINGS, 0, 0, &settings_payload)?;
    // Expand connection flow-control window by 16 MiB
    let wu = (16u32 * 1024 * 1024).to_be_bytes();
    write_h2_frame(&mut stream, FRAME_WINDOW_UPDATE, 0, 0, &wu)?;
    stream
        .flush()
        .map_err(|e| RpcErr::new("GRPC_FLUSH", format!("刷新 HTTP/2 握手失败: {e}")))?;

    Ok(H2Connection {
        stream,
        next_stream_id: 1,
    })
}

fn execute_h2_unary(
    conn: &mut H2Connection,
    port: u16,
    token: &str,
    path: &str,
    proto_body: &[u8],
) -> Result<Vec<u8>, RpcErr> {
    let sid = conn.next_stream_id;
    conn.next_stream_id = conn.next_stream_id.saturating_add(2);

    let authority = format!("127.0.0.1:{port}");
    let header_block = encode_grpc_headers(&authority, path, token);
    write_h2_frame(&mut conn.stream, FRAME_HEADERS, FLAG_END_HEADERS, sid, &header_block)?;

    let mut grpc_payload = Vec::with_capacity(5 + proto_body.len());
    grpc_payload.push(0x00); // uncompressed
    grpc_payload.extend_from_slice(&(proto_body.len() as u32).to_be_bytes());
    grpc_payload.extend_from_slice(proto_body);

    // Chunk into 16KiB DATA frames to guarantee compatibility with default server MAX_FRAME_SIZE.
    let chunk_size = 16_384usize;
    if grpc_payload.is_empty() {
        write_h2_frame(&mut conn.stream, FRAME_DATA, FLAG_END_STREAM, sid, &[])?;
    } else {
        let total = grpc_payload.len();
        let mut offset = 0usize;
        while offset < total {
            let end = (offset + chunk_size).min(total);
            let flags = if end == total { FLAG_END_STREAM } else { 0 };
            write_h2_frame(&mut conn.stream, FRAME_DATA, flags, sid, &grpc_payload[offset..end])?;
            offset = end;
        }
    }
    conn.stream
        .flush()
        .map_err(|e| RpcErr::new("GRPC_FLUSH", format!("发送 gRPC 数据失败: {e}")))?;

    let mut resp_data = Vec::new();
    let mut frames_read = 0usize;
    loop {
        frames_read += 1;
        if frames_read > 2048 {
            return Err(RpcErr::new("GRPC_FRAME_LIMIT", "gRPC 响应帧数超出限制"));
        }
        let (ftype, flags, fsid, payload) = read_h2_frame(&mut conn.stream)?;
        match ftype {
            FRAME_SETTINGS => {
                if (flags & FLAG_ACK) == 0 {
                    write_h2_frame(&mut conn.stream, FRAME_SETTINGS, FLAG_ACK, 0, &[])?;
                    let _ = conn.stream.flush();
                }
            }
            FRAME_PING => {
                if (flags & FLAG_ACK) == 0 && payload.len() == 8 {
                    write_h2_frame(&mut conn.stream, FRAME_PING, FLAG_ACK, 0, &payload)?;
                    let _ = conn.stream.flush();
                }
            }
            FRAME_WINDOW_UPDATE => {}
            FRAME_GOAWAY => {
                return Err(RpcErr::new("GRPC_GOAWAY", "Emulator gRPC 主动关闭连接"));
            }
            FRAME_RST_STREAM if fsid == sid => {
                return Err(RpcErr::new("GRPC_RST", "Emulator gRPC 重置了当前请求流"));
            }
            FRAME_DATA if fsid == sid => {
                let slice = strip_h2_padding(&payload, flags)?;
                if !slice.is_empty() {
                    resp_data.extend_from_slice(slice);
                    if payload.len() >= 65_536 {
                        let inc = (payload.len() as u32).to_be_bytes();
                        let _ = write_h2_frame(&mut conn.stream, FRAME_WINDOW_UPDATE, 0, 0, &inc);
                        let _ = write_h2_frame(&mut conn.stream, FRAME_WINDOW_UPDATE, 0, sid, &inc);
                        let _ = conn.stream.flush();
                    }
                }
                if (flags & FLAG_END_STREAM) != 0 {
                    break;
                }
            }
            FRAME_HEADERS if fsid == sid => {
                if (flags & FLAG_END_STREAM) != 0 {
                    break;
                }
            }
            _ => {}
        }
    }

    if resp_data.len() < 5 {
        return Ok(Vec::new());
    }
    let compressed = resp_data[0];
    if compressed != 0 {
        return Err(RpcErr::new("GRPC_COMPRESSED", "暂不支持压缩的 gRPC 响应"));
    }
    let msg_len = u32::from_be_bytes([resp_data[1], resp_data[2], resp_data[3], resp_data[4]]) as usize;
    if resp_data.len() < 5 + msg_len {
        return Err(RpcErr::new(
            "GRPC_TRUNCATED",
            format!("gRPC 响应截断 ({} < {})", resp_data.len() - 5, msg_len),
        ));
    }
    Ok(resp_data[5..5 + msg_len].to_vec())
}

fn write_h2_frame(
    stream: &mut TcpStream,
    ftype: u8,
    flags: u8,
    stream_id: u32,
    payload: &[u8],
) -> Result<(), RpcErr> {
    let len = payload.len();
    let header = [
        ((len >> 16) & 0xFF) as u8,
        ((len >> 8) & 0xFF) as u8,
        (len & 0xFF) as u8,
        ftype,
        flags,
        ((stream_id >> 24) & 0x7F) as u8,
        ((stream_id >> 16) & 0xFF) as u8,
        ((stream_id >> 8) & 0xFF) as u8,
        (stream_id & 0xFF) as u8,
    ];
    stream
        .write_all(&header)
        .and_then(|_| stream.write_all(payload))
        .map_err(|e| RpcErr::new("GRPC_WRITE", format!("写入 HTTP/2 帧失败: {e}")))
}

fn read_h2_frame(stream: &mut TcpStream) -> Result<(u8, u8, u32, Vec<u8>), RpcErr> {
    let mut head = [0u8; 9];
    stream
        .read_exact(&mut head)
        .map_err(|e| RpcErr::new("GRPC_READ", format!("读取 HTTP/2 帧头失败: {e}")))?;
    let len = ((head[0] as usize) << 16) | ((head[1] as usize) << 8) | (head[2] as usize);
    if len > 16 * 1024 * 1024 {
        return Err(RpcErr::new("GRPC_FRAME_TOO_LARGE", "HTTP/2 帧超过 16MB 限制"));
    }
    let ftype = head[3];
    let flags = head[4];
    let sid = (((head[5] & 0x7F) as u32) << 24)
        | ((head[6] as u32) << 16)
        | ((head[7] as u32) << 8)
        | (head[8] as u32);
    let mut payload = vec![0u8; len];
    if len > 0 {
        stream
            .read_exact(&mut payload)
            .map_err(|e| RpcErr::new("GRPC_READ", format!("读取 HTTP/2 帧体失败: {e}")))?;
    }
    Ok((ftype, flags, sid, payload))
}

fn strip_h2_padding(payload: &[u8], flags: u8) -> Result<&[u8], RpcErr> {
    let mut start = 0usize;
    let mut end = payload.len();
    if (flags & FLAG_PADDED) != 0 {
        if payload.is_empty() {
            return Err(RpcErr::new("GRPC_BAD_PAD", "HTTP/2 padding 异常"));
        }
        let pad_len = payload[0] as usize;
        start += 1;
        if pad_len > end.saturating_sub(start) {
            return Err(RpcErr::new("GRPC_BAD_PAD", "HTTP/2 padding 越界"));
        }
        end -= pad_len;
    }
    if (flags & FLAG_PRIORITY) != 0 {
        start = (start + 5).min(end);
    }
    Ok(&payload[start..end])
}

/// Encode HPACK headers using literal-without-indexing + static table indices (RFC 7541).
pub fn encode_grpc_headers(authority: &str, path: &str, token: &str) -> Vec<u8> {
    let mut buf = Vec::with_capacity(128);
    // :method: POST -> static index 3 => 0x80 | 3 = 0x83
    buf.push(0x83);
    // :scheme: http -> static index 6 => 0x80 | 6 = 0x86
    buf.push(0x86);
    // :path -> static index 4 (literal without indexing, 4-bit prefix: 0x04)
    buf.push(0x04);
    hpack_write_str(&mut buf, path);
    // :authority -> static index 1 (0x01)
    buf.push(0x01);
    hpack_write_str(&mut buf, authority);
    // content-type -> static index 31 => 0x0f, 0x10 (4-bit prefix: 15 + 16 = 31)
    buf.push(0x0f);
    buf.push(16);
    hpack_write_str(&mut buf, "application/grpc");
    // te: trailers -> new name
    buf.push(0x00);
    hpack_write_str(&mut buf, "te");
    hpack_write_str(&mut buf, "trailers");
    if !token.trim().is_empty() {
        // authorization -> static index 23 => 0x0f, 8
        buf.push(0x0f);
        buf.push(8);
        hpack_write_str(&mut buf, &format!("Bearer {}", token.trim()));
    }
    buf
}

fn hpack_write_str(buf: &mut Vec<u8>, s: &str) {
    let bytes = s.as_bytes();
    // 7-bit prefix length with H=0 (raw UTF-8/ASCII)
    let len = bytes.len();
    if len < 127 {
        buf.push(len as u8);
    } else {
        buf.push(127);
        let mut rem = len - 127;
        while rem >= 128 {
            buf.push(((rem & 0x7F) as u8) | 0x80);
            rem >>= 7;
        }
        buf.push(rem as u8);
    }
    buf.extend_from_slice(bytes);
}

// ---- Minimal Protobuf Wire Codec ----

fn pb_write_varint(buf: &mut Vec<u8>, mut val: u64) {
    while val >= 0x80 {
        buf.push(((val as u8) & 0x7F) | 0x80);
        val >>= 7;
    }
    buf.push(val as u8);
}

fn pb_write_varint_field(buf: &mut Vec<u8>, field_num: u32, val: u64) {
    if val == 0 {
        return;
    }
    pb_write_varint(buf, ((field_num as u64) << 3) | 0);
    pb_write_varint(buf, val);
}

fn pb_write_i32_field(buf: &mut Vec<u8>, field_num: u32, val: i32) {
    if val == 0 {
        return;
    }
    pb_write_varint(buf, ((field_num as u64) << 3) | 0);
    pb_write_varint(buf, (val as i64) as u64);
}

fn pb_write_bytes_field(buf: &mut Vec<u8>, field_num: u32, data: &[u8]) {
    if data.is_empty() {
        return;
    }
    pb_write_varint(buf, ((field_num as u64) << 3) | 2);
    pb_write_varint(buf, data.len() as u64);
    buf.extend_from_slice(data);
}

fn pb_write_f64_field(buf: &mut Vec<u8>, field_num: u32, val: f64) {
    if val == 0.0 {
        return;
    }
    pb_write_varint(buf, ((field_num as u64) << 3) | 1);
    buf.extend_from_slice(&val.to_le_bytes());
}

fn pb_read_varint(data: &[u8], pos: &mut usize) -> Option<u64> {
    let mut result = 0u64;
    let mut shift = 0u32;
    while *pos < data.len() && shift < 64 {
        let b = data[*pos];
        *pos += 1;
        result |= ((b & 0x7F) as u64) << shift;
        if (b & 0x80) == 0 {
            return Some(result);
        }
        shift += 7;
    }
    None
}

pub fn encode_touch_event(touches: &[GrpcTouchPoint], display: i32) -> Vec<u8> {
    let mut msg = Vec::with_capacity(touches.len() * 24 + 8);
    for t in touches {
        let mut sub = Vec::with_capacity(20);
        pb_write_i32_field(&mut sub, 1, t.x);
        pb_write_i32_field(&mut sub, 2, t.y);
        pb_write_i32_field(&mut sub, 3, t.identifier);
        pb_write_i32_field(&mut sub, 4, t.pressure);
        if t.pressure > 0 {
            pb_write_i32_field(&mut sub, 5, 10);
            pb_write_i32_field(&mut sub, 6, 10);
        }
        // Always write Touch even if all fields are 0 (e.g. finger 0 release at (0,0))
        pb_write_varint(&mut msg, (1u64 << 3) | 2);
        pb_write_varint(&mut msg, sub.len() as u64);
        msg.extend_from_slice(&sub);
    }
    pb_write_i32_field(&mut msg, 2, display);
    msg
}

pub fn encode_keyboard_event(key: &str, text: &str, event_type: i32) -> Vec<u8> {
    let mut msg = Vec::with_capacity(32);
    // eventType = 3 (0=keydown, 1=keyup, 2=keypress)
    pb_write_i32_field(&mut msg, 3, event_type);
    pb_write_bytes_field(&mut msg, 4, key.as_bytes());
    pb_write_bytes_field(&mut msg, 5, text.as_bytes());
    msg
}

pub fn encode_gps_state(lat: f64, lon: f64, altitude: f64) -> Vec<u8> {
    let mut msg = Vec::with_capacity(32);
    pb_write_varint_field(&mut msg, 1, 1); // passiveUpdate = true
    pb_write_f64_field(&mut msg, 2, lat);
    pb_write_f64_field(&mut msg, 3, lon);
    pb_write_f64_field(&mut msg, 6, altitude);
    msg
}

pub fn decode_image_message(data: &[u8]) -> Result<GrpcScreenshot, RpcErr> {
    let mut pos = 0usize;
    let mut width = 0u32;
    let mut height = 0u32;
    let mut png_bytes = Vec::new();
    while pos < data.len() {
        let Some(tag) = pb_read_varint(data, &mut pos) else {
            break;
        };
        let field = (tag >> 3) as u32;
        let wire = (tag & 0x07) as u8;
        match wire {
            0 => {
                let v = pb_read_varint(data, &mut pos).unwrap_or(0);
                if field == 2 && width == 0 {
                    width = v as u32;
                } else if field == 3 && height == 0 {
                    height = v as u32;
                }
            }
            1 => {
                pos = (pos + 8).min(data.len());
            }
            2 => {
                let len = pb_read_varint(data, &mut pos).unwrap_or(0) as usize;
                let end = (pos + len).min(data.len());
                let slice = &data[pos..end];
                pos = end;
                if field == 1 {
                    let (fw, fh) = decode_image_format(slice);
                    if fw > 0 {
                        width = fw;
                    }
                    if fh > 0 {
                        height = fh;
                    }
                } else if field == 4 {
                    png_bytes = slice.to_vec();
                }
            }
            5 => {
                pos = (pos + 4).min(data.len());
            }
            _ => break,
        }
    }
    if png_bytes.is_empty() {
        return Err(RpcErr::new("GRPC_EMPTY_FRAME", "Emulator gRPC 返回了空图像帧"));
    }
    Ok(GrpcScreenshot {
        png_bytes,
        width,
        height,
    })
}

fn decode_image_format(data: &[u8]) -> (u32, u32) {
    let mut pos = 0usize;
    let mut w = 0u32;
    let mut h = 0u32;
    while pos < data.len() {
        let Some(tag) = pb_read_varint(data, &mut pos) else {
            break;
        };
        let field = (tag >> 3) as u32;
        let wire = (tag & 0x07) as u8;
        match wire {
            0 => {
                let v = pb_read_varint(data, &mut pos).unwrap_or(0);
                if field == 3 {
                    w = v as u32;
                } else if field == 4 {
                    h = v as u32;
                }
            }
            2 => {
                let len = pb_read_varint(data, &mut pos).unwrap_or(0) as usize;
                pos = (pos + len).min(data.len());
            }
            1 => pos = (pos + 8).min(data.len()),
            5 => pos = (pos + 4).min(data.len()),
            _ => break,
        }
    }
    (w, h)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;
    use std::thread;

    #[test]
    fn encodes_touch_and_decodes_image_protobuf() {
        let ev = encode_touch_event(
            &[
                GrpcTouchPoint {
                    x: 540,
                    y: 960,
                    identifier: 0,
                    pressure: 1,
                },
                GrpcTouchPoint {
                    x: 620,
                    y: 1040,
                    identifier: 1,
                    pressure: 1,
                },
            ],
            0,
        );
        assert!(ev.len() > 10);

        // Build synthetic Image { format: { width: 1080, height: 2400 }, image: b"\x89PNG..." }
        let mut fmt = Vec::new();
        pb_write_varint_field(&mut fmt, 3, 1080);
        pb_write_varint_field(&mut fmt, 4, 2400);
        let mut img = Vec::new();
        pb_write_bytes_field(&mut img, 1, &fmt);
        pb_write_bytes_field(&mut img, 4, b"\x89PNG\r\n\x1a\nFAKE");

        let parsed = decode_image_message(&img).unwrap();
        assert_eq!(parsed.width, 1080);
        assert_eq!(parsed.height, 2400);
        assert!(parsed.png_bytes.starts_with(b"\x89PNG"));
    }

    #[test]
    fn executes_h2c_unary_roundtrip_against_mock_server() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let handle = thread::spawn(move || {
            let (mut sock, _) = listener.accept().unwrap();
            let mut preface = [0u8; 24];
            sock.read_exact(&mut preface).unwrap();
            assert_eq!(&preface, H2_PREFACE);
            // Send server SETTINGS
            write_h2_frame(&mut sock, FRAME_SETTINGS, 0, 0, &[]).unwrap();
            let req_sid;
            loop {
                let (ft, flags, sid, _payload) = read_h2_frame(&mut sock).unwrap();
                if ft == FRAME_SETTINGS && (flags & FLAG_ACK) == 0 {
                    write_h2_frame(&mut sock, FRAME_SETTINGS, FLAG_ACK, 0, &[]).unwrap();
                } else if ft == FRAME_DATA && (flags & FLAG_END_STREAM) != 0 {
                    req_sid = sid;
                    break;
                }
            }
            // Build fake Image protobuf response
            let mut fmt = Vec::new();
            pb_write_varint_field(&mut fmt, 3, 720);
            pb_write_varint_field(&mut fmt, 4, 1280);
            let mut img = Vec::new();
            pb_write_bytes_field(&mut img, 1, &fmt);
            pb_write_bytes_field(&mut img, 4, b"\x89PNGMOCK");

            let mut grpc_msg = vec![0u8];
            grpc_msg.extend_from_slice(&(img.len() as u32).to_be_bytes());
            grpc_msg.extend_from_slice(&img);

            // Response headers (:status 200 = 0x88), data, trailers (END_STREAM)
            write_h2_frame(&mut sock, FRAME_HEADERS, FLAG_END_HEADERS, req_sid, &[0x88]).unwrap();
            write_h2_frame(&mut sock, FRAME_DATA, 0, req_sid, &grpc_msg).unwrap();
            write_h2_frame(
                &mut sock,
                FRAME_HEADERS,
                FLAG_END_HEADERS | FLAG_END_STREAM,
                req_sid,
                &[0x00, 0x0b, b'g', b'r', b'p', b'c', b'-', b's', b't', b'a', b't', b'u', b's', 0x01, b'0'],
            )
            .unwrap();
            let _ = sock.flush();
            let _ = sock.shutdown(std::net::Shutdown::Write);
            let mut drain = [0u8; 64];
            let _ = sock.read(&mut drain);
        });

        let client = EmulatorGrpcClient::new(port, String::new());
        let shot = client.get_screenshot(720, 1280).unwrap();
        assert_eq!(shot.width, 720);
        assert_eq!(shot.height, 1280);
        assert_eq!(shot.png_bytes, b"\x89PNGMOCK");
        let _ = handle.join();
    }
}
