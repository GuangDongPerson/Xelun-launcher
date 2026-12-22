//! Saved Minecraft servers and their live status.
//!
//! <p>The list is read from `servers.dat` inside Lunar Electron's configured game directory.
//! Minecraft 1.8.9 stores that file as uncompressed NBT: a root compound containing a `servers`
//! list, where every compound preserves the order shown by the game. Status is obtained with the
//! normal Minecraft Server List Ping handshake; nothing is sent to Mojang or to this project's
//! servers.
//!
//! 已保存的 Minecraft 服务器及其实时状态。
//!
//! <p>列表从 Lunar Electron 配置的游戏目录中的 `servers.dat` 读取。Minecraft 1.8.9 用未压缩 NBT
//! 保存该文件：根 compound 中有 `servers` 列表，每个 compound 的顺序就是游戏内显示的保存顺序。状态
//! 通过标准 Minecraft 服务器列表 ping 握手获取，不向 Mojang 或本项目服务器发送任何内容。

use std::io::{Cursor, Read, Write};
use std::net::{SocketAddr, TcpStream, ToSocketAddrs};
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::time::{Duration, Instant};

use base64::Engine;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};

const MAX_NBT_BYTES: u64 = 8 * 1024 * 1024;
const MAX_DEPTH: usize = 64;
const MAX_ITEMS: usize = 100_000;
const MAX_STATUS_BYTES: usize = 1024 * 1024;
const PROBE_TIMEOUT: Duration = Duration::from_secs(15);

#[derive(Clone, Debug)]
enum Nbt {
    Byte(i8),
    Short(i16),
    Int(i32),
    Long(i64),
    Float(f32),
    Double(f64),
    ByteArray,
    String(String),
    List(Vec<Nbt>),
    Compound(Vec<(String, Nbt)>),
    IntArray,
    LongArray,
}

impl Nbt {
    fn compound_get(&self, name: &str) -> Option<&Nbt> {
        match self {
            Nbt::Compound(fields) => fields
                .iter()
                .find(|(field, _)| field == name)
                .map(|(_, value)| value),
            _ => None,
        }
    }

    fn as_str(&self) -> Option<&str> {
        match self {
            Nbt::String(value) => Some(value),
            _ => None,
        }
    }

    fn find_named_list<'a>(&'a self, name: &str) -> Option<&'a [Nbt]> {
        match self {
            Nbt::Compound(fields) => {
                for (field, value) in fields {
                    if field == name {
                        if let Nbt::List(items) = value {
                            return Some(items);
                        }
                    }
                    if let Some(found) = value.find_named_list(name) {
                        return Some(found);
                    }
                }
                None
            }
            Nbt::List(items) => items.iter().find_map(|item| item.find_named_list(name)),
            _ => None,
        }
    }
}

struct NbtReader<'a> {
    input: &'a [u8],
    cursor: usize,
}

impl<'a> NbtReader<'a> {
    fn new(input: &'a [u8]) -> Self {
        Self { input, cursor: 0 }
    }

    fn take(&mut self, length: usize) -> Result<&'a [u8], String> {
        let end = self
            .cursor
            .checked_add(length)
            .ok_or_else(|| "nbt-overflow".to_string())?;
        if end > self.input.len() {
            return Err("nbt-truncated".into());
        }
        let bytes = &self.input[self.cursor..end];
        self.cursor = end;
        Ok(bytes)
    }

    fn u8(&mut self) -> Result<u8, String> {
        Ok(self.take(1)?[0])
    }

    fn i8(&mut self) -> Result<i8, String> {
        Ok(self.u8()? as i8)
    }

    fn u16(&mut self) -> Result<u16, String> {
        let bytes = self.take(2)?;
        Ok(u16::from_be_bytes([bytes[0], bytes[1]]))
    }

    fn i16(&mut self) -> Result<i16, String> {
        let bytes = self.take(2)?;
        Ok(i16::from_be_bytes([bytes[0], bytes[1]]))
    }

    fn i32(&mut self) -> Result<i32, String> {
        let bytes = self.take(4)?;
        Ok(i32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
    }

    fn i64(&mut self) -> Result<i64, String> {
        let bytes = self.take(8)?;
        let mut array = [0u8; 8];
        array.copy_from_slice(bytes);
        Ok(i64::from_be_bytes(array))
    }

    fn f32(&mut self) -> Result<f32, String> {
        Ok(f32::from_bits(self.i32()? as u32))
    }

    fn f64(&mut self) -> Result<f64, String> {
        Ok(f64::from_bits(self.i64()? as u64))
    }

    fn string(&mut self) -> Result<String, String> {
        let length = self.u16()? as usize;
        decode_modified_utf8(self.take(length)?).ok_or_else(|| "nbt-string".to_string())
    }

    fn count(&mut self) -> Result<usize, String> {
        let count = self.i32()?;
        if count < 0 || count as usize > MAX_ITEMS {
            return Err("nbt-count".into());
        }
        Ok(count as usize)
    }

    fn payload(&mut self, tag: u8, depth: usize) -> Result<Nbt, String> {
        if depth > MAX_DEPTH {
            return Err("nbt-depth".into());
        }
        match tag {
            0 => Ok(Nbt::Byte(0)),
            1 => Ok(Nbt::Byte(self.i8()?)),
            2 => Ok(Nbt::Short(self.i16()?)),
            3 => Ok(Nbt::Int(self.i32()?)),
            4 => Ok(Nbt::Long(self.i64()?)),
            5 => Ok(Nbt::Float(self.f32()?)),
            6 => Ok(Nbt::Double(self.f64()?)),
            7 => {
                let length = self.count()?;
                self.take(length)?;
                Ok(Nbt::ByteArray)
            }
            8 => Ok(Nbt::String(self.string()?)),
            9 => {
                let kind = self.u8()?;
                let count = self.count()?;
                let mut items = Vec::with_capacity(count.min(1024));
                for _ in 0..count {
                    items.push(self.payload(kind, depth + 1)?);
                }
                Ok(Nbt::List(items))
            }
            10 => {
                let mut fields = Vec::new();
                loop {
                    let kind = self.u8()?;
                    if kind == 0 {
                        break;
                    }
                    let name = self.string()?;
                    let value = self.payload(kind, depth + 1)?;
                    fields.push((name, value));
                    if fields.len() > MAX_ITEMS {
                        return Err("nbt-fields".into());
                    }
                }
                Ok(Nbt::Compound(fields))
            }
            11 => {
                let length = self.count()?;
                self.take(length.checked_mul(4).ok_or_else(|| "nbt-overflow".to_string())?)?;
                Ok(Nbt::IntArray)
            }
            12 => {
                let length = self.count()?;
                self.take(length.checked_mul(8).ok_or_else(|| "nbt-overflow".to_string())?)?;
                Ok(Nbt::LongArray)
            }
            _ => Err("nbt-tag".into()),
        }
    }

    fn root(&mut self) -> Result<Nbt, String> {
        let kind = self.u8()?;
        if kind != 10 {
            return Err("nbt-root".into());
        }
        let _name = self.string()?;
        self.payload(kind, 0)
    }
}

/// Java's NBT string writer uses modified UTF-8 (DataOutput.writeUTF), including the two-byte
/// encoding for NUL and six-byte surrogate pairs. Decode those units before forming a Rust string.
/// Java 的 NBT 字符串写入器使用 modified UTF-8（DataOutput.writeUTF），包括 NUL 的二字节表示和
/// 代理对的六字节表示。先还原 UTF-16 单元，再组成 Rust 字符串。
fn decode_modified_utf8(bytes: &[u8]) -> Option<String> {
    let mut units = Vec::with_capacity(bytes.len());
    let mut index = 0usize;
    while index < bytes.len() {
        let first = bytes[index];
        if first & 0x80 == 0 {
            units.push(first as u16);
            index += 1;
        } else if first & 0xe0 == 0xc0 && index + 1 < bytes.len() {
            let second = bytes[index + 1];
            if second & 0xc0 != 0x80 {
                return None;
            }
            units.push((((first & 0x1f) as u16) << 6) | ((second & 0x3f) as u16));
            index += 2;
        } else if first & 0xf0 == 0xe0 && index + 2 < bytes.len() {
            let second = bytes[index + 1];
            let third = bytes[index + 2];
            if second & 0xc0 != 0x80 || third & 0xc0 != 0x80 {
                return None;
            }
            units.push(
                (((first & 0x0f) as u16) << 12)
                    | (((second & 0x3f) as u16) << 6)
                    | ((third & 0x3f) as u16),
            );
            index += 3;
        } else if first & 0xf8 == 0xf0 && index + 3 < bytes.len() {
            // Some external NBT writers emit standard four-byte UTF-8 rather than Java's MUTF-8.
            // 有些外部 NBT 写入器会输出标准四字节 UTF-8，而不是 Java 的 MUTF-8。
            let second = bytes[index + 1];
            let third = bytes[index + 2];
            let fourth = bytes[index + 3];
            if second & 0xc0 != 0x80 || third & 0xc0 != 0x80 || fourth & 0xc0 != 0x80 {
                return None;
            }
            let code = (((first & 0x07) as u32) << 18)
                | (((second & 0x3f) as u32) << 12)
                | (((third & 0x3f) as u32) << 6)
                | ((fourth & 0x3f) as u32);
            let ch = char::from_u32(code)?;
            let mut encoded = [0u16; 2];
            units.extend_from_slice(ch.encode_utf16(&mut encoded));
            index += 4;
        } else {
            return None;
        }
    }
    String::from_utf16(&units).ok()
}

#[derive(Clone, Debug)]
struct SavedServer {
    name: String,
    address: String,
}

fn parse_servers(bytes: &[u8]) -> Result<Vec<SavedServer>, String> {
    let mut reader = NbtReader::new(bytes);
    let root = reader.root()?;
    let items = root.find_named_list("servers").ok_or_else(|| "servers-list".to_string())?;
    let mut servers = Vec::new();
    for item in items {
        let Nbt::Compound(_) = item else {
            continue;
        };
        let address = item
            .compound_get("ip")
            .and_then(Nbt::as_str)
            .unwrap_or("")
            .trim()
            .to_string();
        if address.is_empty() {
            continue;
        }
        let name = item
            .compound_get("name")
            .and_then(Nbt::as_str)
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .unwrap_or(&address)
            .to_string();
        servers.push(SavedServer { name, address });
    }
    Ok(servers)
}

fn write_varint(mut value: i32, output: &mut Vec<u8>) {
    loop {
        let mut byte = (value & 0x7f) as u8;
        value = (value >> 7) & i32::MAX;
        if value != 0 {
            byte |= 0x80;
        }
        output.push(byte);
        if value == 0 {
            break;
        }
    }
}

fn write_string(value: &str, output: &mut Vec<u8>) {
    write_varint(value.len() as i32, output);
    output.extend_from_slice(value.as_bytes());
}

fn read_varint<R: Read>(input: &mut R) -> Result<i32, String> {
    let mut value = 0u32;
    for shift in (0..35).step_by(7) {
        let mut byte = [0u8; 1];
        input.read_exact(&mut byte).map_err(|error| error.kind().to_string())?;
        value |= ((byte[0] & 0x7f) as u32) << shift;
        if byte[0] & 0x80 == 0 {
            return Ok(value as i32);
        }
    }
    Err("varint-too-long".into())
}

fn exchange_ping(stream: &mut TcpStream, deadline: Instant) -> Result<u64, String> {
    let timeout = remaining(deadline)?.min(Duration::from_secs(1));
    stream
        .set_read_timeout(Some(timeout))
        .map_err(|_| "ping-timeout".to_string())?;
    stream
        .set_write_timeout(Some(timeout))
        .map_err(|_| "ping-timeout".to_string())?;
    let payload = 0x4f3a_2b1c_9d8e_7766u64;
    let mut packet = Vec::with_capacity(12);
    write_varint(9, &mut packet);
    write_varint(1, &mut packet);
    packet.extend_from_slice(&payload.to_be_bytes());
    let started = Instant::now();
    stream
        .write_all(&packet)
        .and_then(|_| stream.flush())
        .map_err(|_| "ping-timeout".to_string())?;
    let length = read_varint(stream).map_err(|_| "ping-timeout".to_string())?;
    if length != 9 {
        return Err("ping-protocol".into());
    }
    let mut response = [0u8; 9];
    stream
        .read_exact(&mut response)
        .map_err(|_| "ping-timeout".to_string())?;
    let mut cursor = Cursor::new(response);
    if read_varint(&mut cursor)? != 1 {
        return Err("ping-protocol".into());
    }
    let mut echoed = [0u8; 8];
    cursor
        .read_exact(&mut echoed)
        .map_err(|_| "ping-protocol".to_string())?;
    if u64::from_be_bytes(echoed) != payload {
        return Err("ping-protocol".into());
    }
    Ok(started.elapsed().as_millis().min(u128::from(u64::MAX)) as u64)
}

fn split_address(address: &str) -> (String, u16) {
    let (host, port, _) = split_address_parts(address);
    (host, port)
}

fn split_address_parts(address: &str) -> (String, u16, bool) {
    let value = address.trim();
    if let Some(rest) = value.strip_prefix('[') {
        if let Some(end) = rest.find(']') {
            let host = rest[..end].to_string();
            if let Some(port) = rest[end + 1..]
                .strip_prefix(':')
                .and_then(|text| text.parse::<u16>().ok())
            {
                return (host, port, true);
            }
            return (host, 25565, false);
        }
    }
    if value.matches(':').count() == 1 {
        if let Some((host, port)) = value.rsplit_once(':') {
            if let Ok(port) = port.parse::<u16>() {
                return (host.to_string(), port, true);
            }
        }
    }
    (value.to_string(), 25565, false)
}

/// Minecraft resolves `_minecraft._tcp.<host>` SRV records when no explicit port was saved.
/// Minecraft 在保存地址没有显式端口时，会解析 `_minecraft._tcp.<host>` 的 SRV 记录。
#[cfg(windows)]
fn resolve_srv(host: &str) -> Option<(String, u16)> {
    use std::os::windows::ffi::OsStrExt;
    use std::ptr::null_mut;
    use windows::core::{s, w};
    use windows::Win32::Foundation::FreeLibrary;
    use windows::Win32::System::LibraryLoader::{
        GetProcAddress, LoadLibraryW,
    };

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct DnsSrvData {
        name_target: *mut u16,
        priority: u16,
        weight: u16,
        port: u16,
        _pad: u16,
    }

    #[repr(C)]
    union DnsData {
        srv: DnsSrvData,
        _reserve: *mut std::ffi::c_void,
    }

    #[repr(C)]
    struct DnsRecord {
        next: *mut DnsRecord,
        name: *mut u16,
        record_type: u16,
        data_length: u16,
        flags: u32,
        ttl: u32,
        reserved: u32,
        data: DnsData,
    }

    let module = unsafe { LoadLibraryW(w!("dnsapi.dll")) }.ok()?;
    let Some(query_proc) = (unsafe { GetProcAddress(module, s!("DnsQuery_W")) }) else {
        unsafe {
            let _ = FreeLibrary(module);
        }
        return None;
    };
    let Some(free_proc) = (unsafe { GetProcAddress(module, s!("DnsFree")) }) else {
        unsafe {
            let _ = FreeLibrary(module);
        }
        return None;
    };
    let dns_query: unsafe extern "system" fn(
        *const u16,
        u32,
        u32,
        *mut std::ffi::c_void,
        *mut *mut DnsRecord,
        *mut std::ffi::c_void,
    ) -> u32 = unsafe { std::mem::transmute(query_proc) };
    let free: unsafe extern "system" fn(*const std::ffi::c_void, u32) =
        unsafe { std::mem::transmute(free_proc) };

    let query = format!("_minecraft._tcp.{host}");
    let wide: Vec<u16> = std::ffi::OsStr::new(&query)
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    let mut result: *mut DnsRecord = null_mut();
    let status = unsafe {
        dns_query(
            wide.as_ptr(),
            33,
            0,
            null_mut(),
            &mut result,
            null_mut(),
        )
    };
    if status != 0 || result.is_null() {
        unsafe {
            let _ = FreeLibrary(module);
        }
        return None;
    }

    let mut records = Vec::new();
    let mut current = result;
    while !current.is_null() {
        let record = unsafe { &*current };
        if record.record_type == 33 {
            let srv = unsafe { record.data.srv };
            if !srv.name_target.is_null() {
                let mut length = 0usize;
                unsafe {
                    while *srv.name_target.add(length) != 0 {
                        length += 1;
                    }
                    let target = String::from_utf16_lossy(std::slice::from_raw_parts(
                        srv.name_target,
                        length,
                    ));
                    let target = target.trim_end_matches('.').to_string();
                    if !target.is_empty() {
                        records.push((srv.priority, srv.weight, srv.port, target));
                    }
                }
            }
        }
        current = record.next;
    }
    unsafe {
        free(result as *const _, 1);
        let _ = FreeLibrary(module);
    }
    records.sort_by(|left, right| {
        left.0
            .cmp(&right.0)
            .then_with(|| right.1.cmp(&left.1))
    });
    records
        .into_iter()
        .next()
        .map(|(_, _, port, target)| (target, port))
}

#[cfg(not(windows))]
fn resolve_srv(_host: &str) -> Option<(String, u16)> {
    None
}

fn description_text(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        Value::Array(items) => items.iter().map(description_text).collect(),
        Value::Object(map) => {
            let mut text = String::new();
            if let Some(part) = map.get("text") {
                text.push_str(&description_text(part));
            } else if let Some(part) = map.get("translate") {
                text.push_str(&description_text(part));
            }
            if let Some(parts) = map.get("with").and_then(Value::as_array) {
                for part in parts {
                    let value = description_text(part);
                    if !value.is_empty() {
                        if !text.is_empty() {
                            text.push(' ');
                        }
                        text.push_str(&value);
                    }
                }
            }
            if let Some(parts) = map.get("extra").and_then(Value::as_array) {
                text.push_str(&description_text(&Value::Array(parts.clone())));
            }
            let mut prefix = String::new();
            if let Some(color) = map.get("color").and_then(Value::as_str) {
                let code = match color {
                    "black" => Some('0'),
                    "dark_blue" => Some('1'),
                    "dark_green" => Some('2'),
                    "dark_aqua" => Some('3'),
                    "dark_red" => Some('4'),
                    "dark_purple" => Some('5'),
                    "gold" => Some('6'),
                    "gray" => Some('7'),
                    "dark_gray" => Some('8'),
                    "blue" => Some('9'),
                    "green" => Some('a'),
                    "aqua" => Some('b'),
                    "red" => Some('c'),
                    "light_purple" => Some('d'),
                    "yellow" => Some('e'),
                    "white" => Some('f'),
                    _ => None,
                };
                if let Some(code) = code {
                    prefix.push('§');
                    prefix.push(code);
                }
            }
            for (field, code) in [
                ("obfuscated", 'k'),
                ("bold", 'l'),
                ("strikethrough", 'm'),
                ("underlined", 'n'),
                ("italic", 'o'),
            ] {
                if map.get(field).and_then(Value::as_bool) == Some(true) {
                    prefix.push('§');
                    prefix.push(code);
                }
            }
            if text.is_empty() {
                String::new()
            } else {
                prefix + &text
            }
        }
        _ => String::new(),
    }
}

fn clean_motd(text: &str) -> String {
    let mut output = String::new();
    for ch in text.chars() {
        if ch != '\r' && !ch.is_control() || ch == '\n' {
            output.push(ch);
        }
        if output.chars().count() >= 500 {
            break;
        }
    }
    output.trim().to_string()
}

fn plain_text(text: &str) -> String {
    let mut output = String::new();
    let mut formatting = false;
    for ch in text.chars() {
        if formatting {
            formatting = false;
            continue;
        }
        if ch == '§' {
            formatting = true;
            continue;
        }
        if ch != '\r' && !ch.is_control() || ch == '\n' {
            output.push(ch);
        }
    }
    output.trim().to_string()
}

fn valid_server_icon(raw: &str) -> Option<String> {
    const PREFIX: &str = "data:image/png;base64,";
    let encoded = raw.strip_prefix(PREFIX)?;
    if encoded.len() > 384 * 1024
        || encoded.is_empty()
        || !encoded
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'+' | b'/' | b'='))
    {
        return None;
    }
    let decoded = base64::engine::general_purpose::STANDARD.decode(encoded).ok()?;
    if decoded.len() > 256 * 1024 || !decoded.starts_with(&[137, 80, 78, 71, 13, 10, 26, 10]) {
        return None;
    }
    Some(raw.to_string())
}

fn decode_server_icon(raw: &str) -> Option<Vec<u8>> {
    const PREFIX: &str = concat!("data:", "image/", "png;base64,");
    let encoded = raw.strip_prefix(PREFIX)?;
    if encoded.is_empty() || encoded.len() > 384 * 1024 {
        return None;
    }
    let decoded = base64::engine::general_purpose::STANDARD.decode(encoded).ok()?;
    if decoded.len() > 256 * 1024 || !decoded.starts_with(&[137, 80, 78, 71, 13, 10, 26, 10]) {
        return None;
    }
    Some(decoded)
}

fn icon_cache_path(local: &Path, address: &str) -> PathBuf {
    let mut hasher = Sha256::new();
    hasher.update(address.trim().to_ascii_lowercase().as_bytes());
    local
        .join("server-icons")
        .join(format!("{}.png", hex::encode(hasher.finalize())))
}

fn cached_server_icon(local: &Path, address: &str) -> Option<String> {
    let bytes = std::fs::read(icon_cache_path(local, address)).ok()?;
    if bytes.len() > 256 * 1024 || !bytes.starts_with(&[137, 80, 78, 71, 13, 10, 26, 10]) {
        return None;
    }
    Some(format!(
        concat!("data:", "image/", "png;base64,", "{}"),
        base64::engine::general_purpose::STANDARD.encode(bytes)
    ))
}

fn cache_server_icon(local: &Path, address: &str, raw: &str) -> Option<bool> {
    let bytes = decode_server_icon(raw)?;
    let path = icon_cache_path(local, address);
    let changed = std::fs::read(&path).ok().as_deref() != Some(bytes.as_slice());
    if !changed {
        return Some(false);
    }
    let parent = path.parent()?;
    std::fs::create_dir_all(parent).ok()?;
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|value| value.as_nanos())
        .unwrap_or(0);
    let temp = parent.join(format!("{}-{stamp}.tmp", std::process::id()));
    std::fs::write(&temp, &bytes).ok()?;
    if std::fs::rename(&temp, &path).is_err() {
        let _ = std::fs::remove_file(&path);
        if std::fs::rename(&temp, &path).is_err() {
            let _ = std::fs::remove_file(&temp);
            return None;
        }
    }
    Some(true)
}

fn remaining(deadline: Instant) -> Result<Duration, String> {
    let left = deadline.saturating_duration_since(Instant::now());
    if left.is_zero() {
        Err("timeout".into())
    } else {
        Ok(left)
    }
}

fn join_server_addresses(
    host: &str,
    port: u16,
    deadline: Instant,
) -> Result<Vec<SocketAddr>, String> {
    let host = host.to_string();
    let (sender, receiver) = mpsc::channel();
    std::thread::spawn(move || {
        let result: Result<Vec<SocketAddr>, String> = (host.as_str(), port)
            .to_socket_addrs()
            .map(|addresses| addresses.take(4).collect())
            .map_err(|_| "resolve".to_string());
        let _ = sender.send(result);
    });
    let addrs = receiver
        .recv_timeout(remaining(deadline)?)
        .map_err(|error| match error {
            mpsc::RecvTimeoutError::Timeout => "timeout".to_string(),
            mpsc::RecvTimeoutError::Disconnected => "resolve".to_string(),
        })?
        .map_err(|error| error)?;
    if addrs.is_empty() {
        return Err("resolve".into());
    }
    Ok(addrs)
}

fn connect_server(host: &str, port: u16, deadline: Instant) -> Result<TcpStream, String> {
    let mut last = "connect".to_string();
    for address in join_server_addresses(host, port, deadline)? {
        let budget = remaining(deadline)?;
        match TcpStream::connect_timeout(&address, budget) {
            Ok(stream) => return Ok(stream),
            Err(error) => last = error.kind().to_string(),
        }
    }
    Err(offline_code(&last).into())
}

#[derive(Clone, Debug)]
struct HttpProxy {
    host: String,
    port: u16,
    authorization: Option<String>,
}

fn http_proxy(host: &str) -> Option<HttpProxy> {
    let raw = crate::net::proxy_for(host)?;
    let (scheme, rest) = raw.split_once("://")?;
    if !scheme.eq_ignore_ascii_case("http") {
        return None;
    }
    let authority = rest.split(['/', '?', '#']).next()?.trim();
    let (userinfo, address) = match authority.rsplit_once('@') {
        Some((userinfo, address)) => (Some(userinfo), address),
        None => (None, authority),
    };
    let (host, port) = split_address(address);
    if host.is_empty() {
        return None;
    }
    Some(HttpProxy {
        host,
        port,
        authorization: userinfo.map(|value| {
            format!(
                "Basic {}",
                base64::engine::general_purpose::STANDARD.encode(value.as_bytes())
            )
        }),
    })
}

fn authority(host: &str, port: u16) -> String {
    if host.contains(':') && !host.starts_with('[') {
        format!("[{host}]:{port}")
    } else {
        format!("{host}:{port}")
    }
}

fn connect_via_proxy(
    proxy: &HttpProxy,
    host: &str,
    port: u16,
    deadline: Instant,
) -> Result<TcpStream, String> {
    let mut stream = connect_server(&proxy.host, proxy.port, deadline).map_err(|error| {
        if error == "timeout" {
            "timeout".to_string()
        } else {
            "proxy".to_string()
        }
    })?;
    stream
        .set_write_timeout(Some(remaining(deadline)?))
        .map_err(|_| "proxy".to_string())?;
    stream
        .set_read_timeout(Some(remaining(deadline)?))
        .map_err(|_| "proxy".to_string())?;
    let target = authority(host, port);
    let mut request = format!(
        "CONNECT {target} HTTP/1.1\r\nHost: {target}\r\nProxy-Connection: keep-alive\r\n"
    );
    if let Some(authorization) = &proxy.authorization {
        request.push_str("Proxy-Authorization: ");
        request.push_str(authorization);
        request.push_str("\r\n");
    }
    request.push_str("\r\n");
    stream
        .write_all(request.as_bytes())
        .and_then(|_| stream.flush())
        .map_err(|_| "proxy".to_string())?;

    let mut response = Vec::new();
    let mut buffer = [0u8; 1024];
    while !response.ends_with(b"\r\n\r\n") {
        if response.len() >= 32 * 1024 {
            return Err("proxy".into());
        }
        let read = stream
            .read(&mut buffer)
            .map_err(|error| offline_code(&error.to_string()).to_string())?;
        if read == 0 {
            return Err("proxy".into());
        }
        response.extend_from_slice(&buffer[..read]);
    }
    let line = response
        .split(|byte| *byte == b'\n')
        .next()
        .map(|line| String::from_utf8_lossy(line).to_string())
        .unwrap_or_default();
    let status = line.split_whitespace().nth(1).and_then(|value| value.parse::<u16>().ok());
    if status != Some(200) {
        return Err("proxy".into());
    }
    Ok(stream)
}

fn offline_code(error: &str) -> &'static str {
    let lower = error.to_ascii_lowercase();
    if lower.contains("timed out") || lower.contains("timeout") {
        "timeout"
    } else if lower.contains("refused") {
        "refused"
    } else if lower.contains("resolve") || lower.contains("failed to lookup") {
        "resolve"
    } else {
        "offline"
    }
}

fn status_json(
    server: &SavedServer,
    stream: &mut TcpStream,
    host: &str,
    port: u16,
    deadline: Instant,
) -> Result<Value, String> {
    stream
        .set_read_timeout(Some(remaining(deadline)?))
        .map_err(|error| offline_code(&error.to_string()).to_string())?;
    stream
        .set_write_timeout(Some(remaining(deadline)?))
        .map_err(|error| offline_code(&error.to_string()).to_string())?;
    let status_started = Instant::now();

    let mut handshake = Vec::new();
    write_varint(0, &mut handshake);
    write_varint(47, &mut handshake);
    write_string(host, &mut handshake);
    handshake.extend_from_slice(&port.to_be_bytes());
    write_varint(1, &mut handshake);
    let mut packet = Vec::new();
    write_varint(handshake.len() as i32, &mut packet);
    packet.extend_from_slice(&handshake);
    packet.extend_from_slice(&[1, 0]);
    stream
        .write_all(&packet)
        .and_then(|_| stream.flush())
        .map_err(|error| offline_code(&error.to_string()).to_string())?;

    stream
        .set_read_timeout(Some(remaining(deadline)?))
        .map_err(|error| offline_code(&error.to_string()).to_string())?;
    let length = read_varint(stream).map_err(|error| offline_code(&error).to_string())?;
    if length <= 0 || length as usize > MAX_STATUS_BYTES {
        return Err("protocol".into());
    }
    let mut response = vec![0u8; length as usize];
    stream
        .read_exact(&mut response)
        .map_err(|error| offline_code(&error.to_string()).to_string())?;
    let mut cursor = Cursor::new(response);
    if read_varint(&mut cursor)? != 0 {
        return Err("protocol".into());
    }
    let json_length = read_varint(&mut cursor)?;
    if json_length < 0 || json_length as usize > MAX_STATUS_BYTES {
        return Err("protocol".into());
    }
    let mut body = vec![0u8; json_length as usize];
    cursor.read_exact(&mut body).map_err(|_| "protocol".to_string())?;
    let data: Value = serde_json::from_slice(&body).map_err(|_| "protocol".to_string())?;
    let motd = data
        .get("description")
        .map(description_text)
        .map(|text| clean_motd(&text))
        .unwrap_or_default();
    let icon = data
        .get("favicon")
        .or_else(|| data.get("icon"))
        .and_then(Value::as_str)
        .and_then(valid_server_icon);
    let online = data.pointer("/players/online").and_then(Value::as_u64);
    let max = data.pointer("/players/max").and_then(Value::as_u64);
    let version = data
        .pointer("/version/name")
        .and_then(Value::as_str)
        .map(plain_text)
        .filter(|value| !value.is_empty());
    let status_elapsed = status_started.elapsed().as_millis().min(u128::from(u64::MAX)) as u64;
    let latency_ms = exchange_ping(stream, deadline).unwrap_or(status_elapsed);
    Ok(json!({
        "name": server.name,
        "address": server.address,
        "online": true,
        "status": "online",
        "motd": motd,
        "icon": icon,
        "players": online.zip(max).map(|(online, max)| json!({ "online": online, "max": max })),
        "version": version,
        "latencyMs": latency_ms,
        "error": null
    }))
}

fn probe_route(
    server: &SavedServer,
    handshake_host: &str,
    connect_host: &str,
    port: u16,
    proxy: Option<&HttpProxy>,
    deadline: Instant,
) -> Result<Value, String> {
    let mut stream = match proxy {
        Some(proxy) => connect_via_proxy(proxy, connect_host, port, deadline)?,
        None => connect_server(connect_host, port, deadline)?,
    };
    status_json(server, &mut stream, handshake_host, port, deadline)
}

fn probe(server: &SavedServer) -> Value {
    let (saved_host, saved_port, explicit_port) = split_address_parts(&server.address);
    let (connect_host, port) = if explicit_port {
        (saved_host.clone(), saved_port)
    } else {
        resolve_srv(&saved_host).unwrap_or((saved_host.clone(), saved_port))
    };
    let deadline = Instant::now() + PROBE_TIMEOUT;
    let proxy = http_proxy(&saved_host);
    let result = match proxy {
        None => probe_route(server, &saved_host, &connect_host, port, None, deadline),
        Some(proxy) => {
            let (sender, receiver) = mpsc::channel();
            for via_proxy in [false, true] {
                let sender = sender.clone();
                let server = server.clone();
                let handshake_host = saved_host.clone();
                let connect_host = connect_host.clone();
                let proxy = if via_proxy { Some(proxy.clone()) } else { None };
                std::thread::spawn(move || {
                    let result = probe_route(
                        &server,
                        &handshake_host,
                        &connect_host,
                        port,
                        proxy.as_ref(),
                        deadline,
                    );
                    let _ = sender.send(result);
                });
            }
            drop(sender);
            let mut last = "timeout".to_string();
            let mut pending = 2;
            while pending > 0 {
                let left = match remaining(deadline) {
                    Ok(value) => value,
                    Err(error) => {
                        last = error;
                        break;
                    }
                };
                match receiver.recv_timeout(left) {
                    Ok(Ok(value)) => return value,
                    Ok(Err(error)) => {
                        last = error;
                        pending -= 1;
                    }
                    Err(mpsc::RecvTimeoutError::Timeout) => {
                        last = "timeout".into();
                        break;
                    }
                    Err(mpsc::RecvTimeoutError::Disconnected) => break,
                }
            }
            Err(last)
        }
    };
    match result {
        Ok(value) => value,
        Err(error) => json!({
            "name": server.name,
            "address": server.address,
            "online": false,
            "status": "offline",
            "motd": "",
            "icon": null,
            "players": null,
            "version": null,
            "latencyMs": null,
            "error": offline_code(&error)
        }),
    }
}

fn game_directory(local: &Path) -> Option<PathBuf> {
    crate::client_launch::lunar_game_directory(local)
}

fn load_saved(local: &Path) -> Result<(PathBuf, Vec<SavedServer>), &'static str> {
    let game_dir = game_directory(local).ok_or("config-missing")?;
    let file = game_dir.join("servers.dat");
    let metadata = std::fs::metadata(&file).map_err(|_| "servers-missing")?;
    if metadata.len() > MAX_NBT_BYTES {
        return Err("servers-invalid");
    }
    let bytes = std::fs::read(&file).map_err(|_| "servers-missing")?;
    let servers = parse_servers(&bytes).map_err(|_| "servers-invalid")?;
    Ok((game_dir, servers))
}

/// Return the saved list immediately, before any network work starts.
/// 在任何网络工作开始之前立即返回保存列表。
pub fn saved(local: &Path) -> Value {
    match load_saved(local) {
        Ok((game_dir, servers)) => json!({
            "ok": true,
            "gameDir": game_dir,
            "servers": servers
                .into_iter()
                .map(|server| {
                    let icon = cached_server_icon(local, &server.address);
                    let icon_from_cache = icon.is_some();
                    json!({
                        "name": server.name,
                        "address": server.address,
                        "icon": icon.map(|value| json!(value)).unwrap_or(Value::Null),
                        "iconFromCache": icon_from_cache
                    })
                })
                .collect::<Vec<_>>()
        }),
        Err(code) => json!({ "ok": false, "code": code }),
    }
}

/// Probe one saved entry without changing the file or list order.
/// 探测一个保存条目，不修改文件或列表顺序。
pub fn probe_saved(local: &Path, index: usize) -> Value {
    match load_saved(local) {
        Ok((_, servers)) => {
            let Some(server) = servers.get(index) else {
                return json!({ "online": false, "status": "offline", "error": "offline" });
            };
            let mut result = probe(server);
            if let Some(raw) = result["icon"].as_str().map(str::to_string) {
                if let Some(changed) = cache_server_icon(local, &server.address, &raw) {
                    result["iconFromCache"] = json!(false);
                    result["iconChanged"] = json!(changed);
                    result["icon"] = json!(raw);
                }
            } else if let Some(cached) = cached_server_icon(local, &server.address) {
                result["icon"] = json!(cached);
                result["iconFromCache"] = json!(true);
                result["iconChanged"] = json!(false);
            }
            result
        }
        Err(code) => json!({ "online": false, "status": "offline", "error": code }),
    }
}

#[cfg(test)]
mod tests {
    use super::{
        authority, cache_server_icon, cached_server_icon, clean_motd, connect_via_proxy,
        parse_servers, probe, read_varint, split_address, valid_server_icon, write_varint,
        HttpProxy, SavedServer,
    };
    use base64::Engine;
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::time::{Duration, Instant};

    fn nbt_string(value: &str) -> Vec<u8> {
        let mut output = Vec::new();
        output.extend_from_slice(&(value.len() as u16).to_be_bytes());
        output.extend_from_slice(value.as_bytes());
        output
    }

    fn compound(fields: &[(&str, &str)]) -> Vec<u8> {
        let mut output = Vec::new();
        for (name, value) in fields {
            output.push(8);
            output.extend_from_slice(&nbt_string(name));
            output.extend_from_slice(&nbt_string(value));
        }
        output.push(0);
        output
    }

    fn server_nbt() -> Vec<u8> {
        let one = compound(&[("name", "中文服"), ("ip", "one.example:25565")]);
        let two = compound(&[("name", "Two"), ("ip", "two.example")]);
        let mut output = vec![10, 0, 0, 9];
        output.extend_from_slice(&nbt_string("servers"));
        output.push(10);
        output.extend_from_slice(&2i32.to_be_bytes());
        output.extend_from_slice(&one);
        output.extend_from_slice(&two);
        output.push(0);
        output
    }

    #[test]
    fn saved_servers_keep_file_order_and_names() {
        let servers = parse_servers(&server_nbt()).unwrap();
        assert_eq!(servers.len(), 2);
        assert_eq!(servers[0].name, "中文服");
        assert_eq!(servers[0].address, "one.example:25565");
        assert_eq!(servers[1].name, "Two");
        assert_eq!(servers[1].address, "two.example");
    }

    #[test]
    fn addresses_and_motd_are_normalised() {
        assert_eq!(split_address("host.example"), ("host.example".into(), 25565));
        assert_eq!(split_address("host.example:25570"), ("host.example".into(), 25570));
        assert_eq!(split_address("[::1]:25571"), ("::1".into(), 25571));
        assert_eq!(clean_motd("§aHello §lWorld\nLine"), "§aHello §lWorld\nLine");
    }

    #[test]
    fn server_icons_must_be_png_data_uris() {
        let png = [137u8, 80, 78, 71, 13, 10, 26, 10, 0, 0];
        let encoded = base64::engine::general_purpose::STANDARD.encode(png);
        let uri = format!("data:image/png;base64,{encoded}");
        assert!(valid_server_icon(&uri).is_some());
        assert!(valid_server_icon("javascript:alert(1)").is_none());
    }

    #[test]
    fn http_proxy_creates_a_raw_tcp_tunnel() {
        let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let port = listener.local_addr().unwrap().port();
        let proxy = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut request = Vec::new();
            let mut buffer = [0u8; 512];
            while !request.ends_with(b"\r\n\r\n") {
                let read = stream.read(&mut buffer).unwrap();
                assert!(read > 0);
                request.extend_from_slice(&buffer[..read]);
            }
            let text = String::from_utf8_lossy(&request);
            assert!(text.starts_with("CONNECT example.com:25565 HTTP/1.1\r\n"));
            stream
                .write_all(b"HTTP/1.1 200 Connection Established\r\n\r\n")
                .unwrap();
            let mut payload = [0u8; 4];
            stream.read_exact(&mut payload).unwrap();
            assert_eq!(&payload, b"ping");
        });
        let mut stream = connect_via_proxy(
            &HttpProxy {
                host: "127.0.0.1".into(),
                port,
                authorization: None,
            },
            "example.com",
            25565,
            Instant::now() + Duration::from_secs(2),
        )
        .unwrap();
        stream.write_all(b"ping").unwrap();
        proxy.join().unwrap();
        assert_eq!(authority("::1", 25565), "[::1]:25565");
    }

    #[test]
    fn server_icons_are_reused_and_replaced_when_changed() {
        let root = std::env::temp_dir().join(format!(
            "xelun-icon-cache-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let first_png = [137u8, 80, 78, 71, 13, 10, 26, 10, 1];
        let second_png = [137u8, 80, 78, 71, 13, 10, 26, 10, 2];
        let first = format!(
            concat!("data:", "image/", "png;base64,", "{}"),
            base64::engine::general_purpose::STANDARD.encode(first_png)
        );
        let second = format!(
            concat!("data:", "image/", "png;base64,", "{}"),
            base64::engine::general_purpose::STANDARD.encode(second_png)
        );

        assert_eq!(cache_server_icon(&root, "mc.example:25565", &first), Some(true));
        assert_eq!(
            cached_server_icon(&root, "mc.example:25565").as_deref(),
            Some(first.as_str())
        );
        assert_eq!(cache_server_icon(&root, "mc.example:25565", &first), Some(false));
        assert_eq!(cache_server_icon(&root, "mc.example:25565", &second), Some(true));
        assert_eq!(
            cached_server_icon(&root, "mc.example:25565").as_deref(),
            Some(second.as_str())
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn status_ping_reads_motd_icon_and_players() {
        let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let port = listener.local_addr().unwrap().port();
        let icon_base64 = base64::engine::general_purpose::STANDARD
            .encode([137u8, 80, 78, 71, 13, 10, 26, 10, 0, 0]);
        let icon = format!("data:image/png;base64,{icon_base64}");
        let status = serde_json::json!({
            "description": { "text": "§aHello ", "extra": [{ "text": "World" }] },
            "players": { "online": 3, "max": 20 },
            "version": { "name": "1.8.9" },
            "favicon": icon
        });
        let status = status.to_string();
        let server = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let handshake_len = read_varint(&mut stream).unwrap() as usize;
            let mut handshake = vec![0u8; handshake_len];
            stream.read_exact(&mut handshake).unwrap();
            assert_eq!(read_varint(&mut stream).unwrap(), 1);
            assert_eq!(read_varint(&mut stream).unwrap(), 0);

            let mut packet = Vec::new();
            write_varint(0, &mut packet);
            write_varint(status.len() as i32, &mut packet);
            packet.extend_from_slice(status.as_bytes());
            let mut framed = Vec::new();
            write_varint(packet.len() as i32, &mut framed);
            framed.extend_from_slice(&packet);
            stream.write_all(&framed).unwrap();
            assert_eq!(read_varint(&mut stream).unwrap(), 9);
            let mut ping = [0u8; 9];
            stream.read_exact(&mut ping).unwrap();
            stream.write_all(&[9]).unwrap();
            stream.write_all(&ping).unwrap();
        });
        let result = probe(&SavedServer {
            name: "Local".into(),
            address: format!("127.0.0.1:{port}"),
        });
        server.join().unwrap();
        assert_eq!(result["online"], serde_json::json!(true));
        assert_eq!(result["status"], serde_json::json!("online"));
        assert_eq!(result["motd"], serde_json::json!("§aHello World"));
        assert_eq!(result["players"]["online"], serde_json::json!(3));
        assert_eq!(result["version"], serde_json::json!("1.8.9"));
        assert!(
            result["icon"]
                .as_str()
                .is_some_and(|icon| icon.starts_with("data:image/png;base64,")),
            "{result}"
        );
    }
}
