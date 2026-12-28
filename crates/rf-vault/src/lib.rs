//! Local encrypted vault: one password-protected container file holding arbitrary documents.
//! PBKDF2-HMAC-SHA256 (120k rounds, random 16-byte salt) derives an AES-256-GCM key; the whole file
//! list and contents are encrypted together, authenticated by GCM. Nothing is readable without the password.

use std::fs;
use std::num::NonZeroU32;
use std::path::{Path, PathBuf};

use anyhow::{Context as _, Result, anyhow, bail};
use ring::aead::{self, Aad, LessSafeKey, Nonce, UnboundKey};
use ring::rand::{SecureRandom, SystemRandom};
use ring::pbkdf2;

const MAGIC: &[u8; 8] = b"RFVAULT1";
const ITERATIONS: u32 = 120_000;
const SALT_LEN: usize = 16;
const NONCE_LEN: usize = 12;
const TAG_LEN: usize = 16;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VaultFile {
    pub name: String,
    pub data: Vec<u8>,
}

#[derive(Debug, Clone)]
pub struct Vault {
    pub path: PathBuf,
    salt: [u8; SALT_LEN],
    key: [u8; 32],
    pub files: Vec<VaultFile>,
}

fn derive(salt: &[u8], password: &str) -> [u8; 32] {
    let mut key = [0u8; 32];
    pbkdf2::derive(pbkdf2::PBKDF2_HMAC_SHA256, NonZeroU32::new(ITERATIONS).unwrap(), salt, password.as_bytes(), &mut key);
    key
}

fn encode(files: &[VaultFile]) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend_from_slice(&(files.len() as u32).to_le_bytes());
    for f in files {
        out.extend_from_slice(&(f.name.len() as u32).to_le_bytes());
        out.extend_from_slice(f.name.as_bytes());
        out.extend_from_slice(&(f.data.len() as u64).to_le_bytes());
        out.extend_from_slice(&f.data);
    }
    out
}

fn decode(mut b: &[u8]) -> Result<Vec<VaultFile>> {
    fn take<'a>(b: &mut &'a [u8], n: usize) -> Result<&'a [u8]> {
        if b.len() < n {
            bail!("corrupt vault");
        }
        let (a, rest) = b.split_at(n);
        *b = rest;
        Ok(a)
    }
    let n = u32::from_le_bytes(take(&mut b, 4)?.try_into().unwrap()) as usize;
    let mut files = Vec::with_capacity(n.min(1024));
    for _ in 0..n {
        let nl = u32::from_le_bytes(take(&mut b, 4)?.try_into().unwrap()) as usize;
        let name = String::from_utf8(take(&mut b, nl)?.to_vec())?;
        let dl = u64::from_le_bytes(take(&mut b, 8)?.try_into().unwrap()) as usize;
        let data = take(&mut b, dl)?.to_vec();
        files.push(VaultFile { name, data });
    }
    Ok(files)
}

impl Vault {
    /// Creates a new empty vault at `path` (fails when the file exists already).
    pub fn create(path: &Path, password: &str) -> Result<Self> {
        if password.is_empty() {
            bail!("password is empty");
        }
        if path.exists() {
            bail!("vault already exists");
        }
        let mut salt = [0u8; SALT_LEN];
        SystemRandom::new().fill(&mut salt).map_err(|_| anyhow!("random failed"))?;
        let vault = Self { path: path.to_path_buf(), salt, key: derive(&salt, password), files: Vec::new() };
        vault.save()?;
        Ok(vault)
    }

    /// Opens and decrypts a vault; a wrong password or a tampered file is an error.
    pub fn open(path: &Path, password: &str) -> Result<Self> {
        let bytes = fs::read(path).with_context(|| format!("read {}", path.display()))?;
        if bytes.len() < 8 + SALT_LEN + NONCE_LEN + TAG_LEN || &bytes[..8] != MAGIC {
            bail!("not a vault file");
        }
        let salt: [u8; SALT_LEN] = bytes[8..8 + SALT_LEN].try_into().unwrap();
        let nonce = bytes[8 + SALT_LEN..8 + SALT_LEN + NONCE_LEN].to_vec();
        let key = derive(&salt, password);
        let mut ct = bytes[8 + SALT_LEN + NONCE_LEN..].to_vec();
        let k = LessSafeKey::new(UnboundKey::new(&aead::AES_256_GCM, &key).map_err(|_| anyhow!("key"))?);
        let plain = k
            .open_in_place(Nonce::assume_unique_for_key(nonce.try_into().unwrap()), Aad::empty(), &mut ct)
            .map_err(|_| anyhow!("wrong password"))?;
        let files = decode(plain)?;
        Ok(Self { path: path.to_path_buf(), salt, key, files })
    }

    /// Encrypts and writes the vault atomically (temp file + rename).
    pub fn save(&self) -> Result<()> {
        let mut nonce = [0u8; NONCE_LEN];
        SystemRandom::new().fill(&mut nonce).map_err(|_| anyhow!("random failed"))?;
        let mut ct = encode(&self.files);
        let k = LessSafeKey::new(UnboundKey::new(&aead::AES_256_GCM, &self.key).map_err(|_| anyhow!("key"))?);
        k.seal_in_place_append_tag(Nonce::assume_unique_for_key(nonce), Aad::empty(), &mut ct).map_err(|_| anyhow!("encrypt failed"))?;
        let mut out = Vec::with_capacity(8 + SALT_LEN + NONCE_LEN + ct.len());
        out.extend_from_slice(MAGIC);
        out.extend_from_slice(&self.salt);
        out.extend_from_slice(&nonce);
        out.extend_from_slice(&ct);
        if let Some(dir) = self.path.parent() {
            fs::create_dir_all(dir)?;
        }
        let tmp = self.path.with_extension("rfvault.tmp");
        fs::write(&tmp, &out)?;
        fs::rename(&tmp, &self.path)?;
        Ok(())
    }

    /// Adds a file's bytes under its file name (a name already present gets " (2)", " (3)"…).
    pub fn add_bytes(&mut self, name: &str, data: Vec<u8>) -> String {
        let base = name.rsplit(['/', '\\']).next().unwrap_or(name).to_string();
        let (stem, ext) = match base.rsplit_once('.') {
            Some((s, e)) if !s.is_empty() => (s.to_string(), format!(".{e}")),
            _ => (base.clone(), String::new()),
        };
        let mut candidate = base.clone();
        let mut n = 2;
        while self.files.iter().any(|f| f.name.eq_ignore_ascii_case(&candidate)) {
            candidate = format!("{stem} ({n}){ext}");
            n += 1;
        }
        self.files.push(VaultFile { name: candidate.clone(), data });
        candidate
    }

    /// Adds a file from disk and saves the vault.
    pub fn import_path(&mut self, path: &Path) -> Result<String> {
        let data = fs::read(path).with_context(|| format!("read {}", path.display()))?;
        let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "file".into());
        let added = self.add_bytes(&name, data);
        self.save()?;
        Ok(added)
    }

    /// Writes a stored file out to `dest_dir` (deduplicated name) and returns its path.
    pub fn extract(&self, name: &str, dest_dir: &Path) -> Result<PathBuf> {
        let f = self.files.iter().find(|f| f.name == name).ok_or_else(|| anyhow!("not in vault"))?;
        fs::create_dir_all(dest_dir)?;
        let mut target = dest_dir.join(&f.name);
        if target.exists() {
            let p = Path::new(&f.name);
            let stem = p.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| f.name.clone());
            let ext = p.extension().map(|e| format!(".{}", e.to_string_lossy())).unwrap_or_default();
            let mut n = 2;
            loop {
                target = dest_dir.join(format!("{stem} ({n}){ext}"));
                if !target.exists() {
                    break;
                }
                n += 1;
            }
        }
        fs::write(&target, &f.data)?;
        Ok(target)
    }

    pub fn remove(&mut self, name: &str) -> Result<()> {
        let before = self.files.len();
        self.files.retain(|f| f.name != name);
        if self.files.len() == before {
            bail!("not in vault");
        }
        self.save()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn create_import_reopen_and_reject_wrong_password() {
        let dir = std::env::temp_dir().join(format!("rf-vault-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let p = dir.join("我的保险箱.rfvault");
        let mut v = Vault::create(&p, "correct horse").unwrap();
        v.add_bytes("证件.txt", b"secret data".to_vec());
        v.save().unwrap();
        // the container on disk must not contain the plaintext
        let raw = fs::read(&p).unwrap();
        assert!(!raw.windows(6).any(|w| w == b"secret"));
        assert!(Vault::open(&p, "wrong").is_err());
        let v2 = Vault::open(&p, "correct horse").unwrap();
        assert_eq!(v2.files.len(), 1);
        assert_eq!(v2.files[0].data, b"secret data");
        let out = v2.extract("证件.txt", &dir.join("out")).unwrap();
        assert_eq!(fs::read(out).unwrap(), b"secret data");
        let _ = fs::remove_dir_all(&dir);
    }
}
