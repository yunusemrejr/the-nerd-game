//! Versioned binary blobs for `Mlp` and `Gru`, with an FNV-1a checksum.
//!
//! Layout (all integers little endian):
//! `magic: [u8; 4]`, `u32 version = 1`, `u32 unit count`, per unit
//! `u32 n_in, u32 n_out, u8 activation id` (GRU: `u32 n_in, u32 n_hidden, u8 1`),
//! then every parameter as f32 in `Params` order, then a `u32` FNV-1a of all
//! bytes before it.

use crate::nn::{Activation, Dense, Gru, Mlp, Params};

const MLP_MAGIC: [u8; 4] = *b"NNW1";
const GRU_MAGIC: [u8; 4] = *b"GRU1";
const VERSION: u32 = 1;
const FNV_OFFSET: u32 = 0x811C_9DC5;
const FNV_PRIME: u32 = 0x0100_0019;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BlobError {
    BadMagic,
    BadVersion,
    Truncated,
    BadChecksum,
    Shape,
}

impl std::fmt::Display for BlobError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let text = match self {
            BlobError::BadMagic => "bad magic",
            BlobError::BadVersion => "unsupported version",
            BlobError::Truncated => "blob is truncated",
            BlobError::BadChecksum => "checksum mismatch",
            BlobError::Shape => "layer shape is inconsistent",
        };
        f.write_str(text)
    }
}

impl std::error::Error for BlobError {}

fn fnv1a(bytes: &[u8]) -> u32 {
    let mut h = FNV_OFFSET;
    for &b in bytes {
        h ^= b as u32;
        h = h.wrapping_mul(FNV_PRIME);
    }
    h
}

fn put_u32(out: &mut Vec<u8>, v: u32) {
    out.extend_from_slice(&v.to_le_bytes());
}

fn put_f32(out: &mut Vec<u8>, v: f32) {
    out.extend_from_slice(&v.to_le_bytes());
}

fn finish(mut out: Vec<u8>) -> Vec<u8> {
    let sum = fnv1a(&out);
    put_u32(&mut out, sum);
    out
}

fn read_u32(bytes: &[u8], at: usize) -> Result<u32, BlobError> {
    let end = at.checked_add(4).ok_or(BlobError::Truncated)?;
    let s = bytes.get(at..end).ok_or(BlobError::Truncated)?;
    Ok(u32::from_le_bytes([s[0], s[1], s[2], s[3]]))
}

/// Read `n` little-endian f32 values starting at `*off`.
fn read_f32s(bytes: &[u8], off: &mut usize, n: usize) -> Result<Vec<f32>, BlobError> {
    let len = n.checked_mul(4).ok_or(BlobError::Shape)?;
    let end = off.checked_add(len).ok_or(BlobError::Truncated)?;
    let slice = bytes.get(*off..end).ok_or(BlobError::Truncated)?;
    let mut values = Vec::with_capacity(n);
    for chunk in slice.chunks_exact(4) {
        values.push(f32::from_le_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]));
    }
    *off = end;
    Ok(values)
}

fn check_header(bytes: &[u8], magic: &[u8; 4]) -> Result<(u32, usize), BlobError> {
    if bytes.len() < 4 {
        return Err(BlobError::Truncated);
    }
    if &bytes[..4] != magic {
        return Err(BlobError::BadMagic);
    }
    if bytes.len() < 8 {
        return Err(BlobError::Truncated);
    }
    let version = read_u32(bytes, 4)?;
    if version != VERSION {
        return Err(BlobError::BadVersion);
    }
    if bytes.len() < 12 {
        return Err(BlobError::Truncated);
    }
    Ok((read_u32(bytes, 8)?, 12))
}

fn check_checksum(bytes: &[u8]) -> Result<(), BlobError> {
    let body_len = bytes.len() - 4;
    let stored = read_u32(bytes, body_len)?;
    if fnv1a(&bytes[..body_len]) != stored {
        return Err(BlobError::BadChecksum);
    }
    Ok(())
}

impl Mlp {
    pub fn to_blob(&self) -> Vec<u8> {
        let mut out = Vec::new();
        out.extend_from_slice(&MLP_MAGIC);
        put_u32(&mut out, VERSION);
        put_u32(&mut out, self.layers.len() as u32);
        for (layer, act) in self.layers.iter().zip(self.acts.iter()) {
            put_u32(&mut out, layer.n_in as u32);
            put_u32(&mut out, layer.n_out as u32);
            out.push(act.id());
        }
        let mut params = vec![0.0f32; self.param_count()];
        self.write_params(&mut params);
        for p in params {
            put_f32(&mut out, p);
        }
        finish(out)
    }

    pub fn from_blob(bytes: &[u8]) -> Result<Mlp, BlobError> {
        let (count, header_start) = check_header(bytes, &MLP_MAGIC)?;
        let count = count as usize;
        if count == 0 {
            return Err(BlobError::Shape);
        }
        let header_len = header_start
            .checked_add(count.checked_mul(9).ok_or(BlobError::Shape)?)
            .ok_or(BlobError::Shape)?;
        if bytes.len() < header_len {
            return Err(BlobError::Truncated);
        }

        let mut meta = Vec::with_capacity(count);
        let mut off = header_start;
        let mut param_count = 0usize;
        for _ in 0..count {
            let n_in = read_u32(bytes, off)? as usize;
            let n_out = read_u32(bytes, off + 4)? as usize;
            let act_id = bytes[off + 8];
            off += 9;
            if n_in == 0 || n_out == 0 {
                return Err(BlobError::Shape);
            }
            let weights = n_out.checked_mul(n_in).ok_or(BlobError::Shape)?;
            param_count = param_count
                .checked_add(weights)
                .and_then(|p| p.checked_add(n_out))
                .ok_or(BlobError::Shape)?;
            meta.push((n_in, n_out, act_id));
        }

        let expected = header_len
            .checked_add(param_count.checked_mul(4).ok_or(BlobError::Shape)?)
            .and_then(|n| n.checked_add(4))
            .ok_or(BlobError::Shape)?;
        if bytes.len() < expected {
            return Err(BlobError::Truncated);
        }
        if bytes.len() > expected {
            return Err(BlobError::Shape);
        }
        check_checksum(bytes)?;

        let mut sizes = Vec::with_capacity(count + 1);
        sizes.push(meta[0].0);
        let mut acts = Vec::with_capacity(count);
        let mut layers = Vec::with_capacity(count);
        let mut off = header_len;
        for (n_in, n_out, act_id) in meta {
            let act = Activation::from_id(act_id).ok_or(BlobError::Shape)?;
            if n_in != *sizes.last().expect("sizes started above") {
                return Err(BlobError::Shape);
            }
            sizes.push(n_out);
            acts.push(act);
            let w = read_f32s(bytes, &mut off, n_in * n_out)?;
            let b = read_f32s(bytes, &mut off, n_out)?;
            layers.push(Dense { n_in, n_out, w, b });
        }
        Ok(Mlp::from_parts(sizes, acts, layers))
    }
}

impl Gru {
    pub fn to_blob(&self) -> Vec<u8> {
        let mut out = Vec::new();
        out.extend_from_slice(&GRU_MAGIC);
        put_u32(&mut out, VERSION);
        put_u32(&mut out, 1);
        put_u32(&mut out, self.n_in as u32);
        put_u32(&mut out, self.n_hidden as u32);
        out.push(Activation::Tanh.id());
        let mut params = vec![0.0f32; self.param_count()];
        self.write_params(&mut params);
        for p in params {
            put_f32(&mut out, p);
        }
        finish(out)
    }

    pub fn from_blob(bytes: &[u8]) -> Result<Gru, BlobError> {
        let (count, header_start) = check_header(bytes, &GRU_MAGIC)?;
        if count != 1 {
            return Err(BlobError::Shape);
        }
        let n_in = read_u32(bytes, header_start)? as usize;
        let n_hidden = read_u32(bytes, header_start + 4)? as usize;
        if bytes.len() <= header_start + 8 {
            return Err(BlobError::Truncated);
        }
        let act_id = bytes[header_start + 8];
        let header_len = header_start + 9;
        if n_in == 0 || n_hidden == 0 {
            return Err(BlobError::Shape);
        }

        let hidden_width = (n_in + n_hidden)
            .checked_mul(n_hidden)
            .ok_or(BlobError::Shape)?;
        let weights = hidden_width.checked_mul(3).ok_or(BlobError::Shape)?;
        let biases = n_hidden.checked_mul(3).ok_or(BlobError::Shape)?;
        let param_count = weights.checked_add(biases).ok_or(BlobError::Shape)?;
        let expected = header_len
            .checked_add(param_count.checked_mul(4).ok_or(BlobError::Shape)?)
            .and_then(|n| n.checked_add(4))
            .ok_or(BlobError::Shape)?;
        if bytes.len() < expected {
            return Err(BlobError::Truncated);
        }
        if bytes.len() > expected {
            return Err(BlobError::Shape);
        }
        check_checksum(bytes)?;

        if Activation::from_id(act_id) != Some(Activation::Tanh) {
            return Err(BlobError::Shape);
        }

        let mut off = header_len;
        let w_z = read_f32s(bytes, &mut off, hidden_width)?;
        let w_r = read_f32s(bytes, &mut off, hidden_width)?;
        let w_n = read_f32s(bytes, &mut off, hidden_width)?;
        let b_z = read_f32s(bytes, &mut off, n_hidden)?;
        let b_r = read_f32s(bytes, &mut off, n_hidden)?;
        let b_n = read_f32s(bytes, &mut off, n_hidden)?;
        Ok(Gru::from_weights(
            n_in,
            n_hidden,
            [w_z, w_r, w_n],
            [b_z, b_r, b_n],
        ))
    }
}
