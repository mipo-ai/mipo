//! Pure-Rust Local Root CA & multi-SAN leaf TLS certificate generator (using `rcgen`).
//! Private keys are restricted to POSIX 0600 inside `app_data/mipo.devstack/certs/`.

use crate::platform::{set_private_file_mode, trust_root_ca_os};
use crate::sites::is_valid_domain;
use crate::state::WorkspacePaths;
use rcgen::{
    BasicConstraints, Certificate, CertificateParams, DistinguishedName, DnType, ExtendedKeyUsagePurpose,
    IsCa, KeyPair, KeyUsagePurpose, SanType,
};
use serde::{Deserialize, Serialize};
use std::fs;
use std::net::IpAddr;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SslStatus {
    pub ca_exists: bool,
    pub ca_cert_path: String,
    pub ca_key_exists: bool,
    pub ca_common_name: String,
    pub issued_domains: Vec<String>,
}

pub fn ca_cert_path(ws: &WorkspacePaths) -> PathBuf {
    ws.certs_dir.join("mipo-dev-root-ca.crt")
}

pub fn ca_key_path(ws: &WorkspacePaths) -> PathBuf {
    ws.certs_dir.join("mipo-dev-root-ca.key")
}

pub fn site_cert_paths(ws: &WorkspacePaths, domain: &str) -> Result<(PathBuf, PathBuf), String> {
    if !is_valid_domain(domain) {
        return Err(format!("Invalid domain for TLS certificate: {domain}"));
    }
    let clean = domain.trim().to_ascii_lowercase();
    let dir = ws.certs_dir.join(&clean);
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    Ok((dir.join("fullchain.crt"), dir.join("server.key")))
}

pub fn get_ssl_status(ws: &WorkspacePaths, ca_common_name: &str) -> SslStatus {
    let crt = ca_cert_path(ws);
    let key = ca_key_path(ws);
    let mut issued = Vec::new();
    if let Ok(entries) = fs::read_dir(&ws.certs_dir) {
        for entry in entries.flatten() {
            let p = entry.path();
            if p.is_dir() && p.join("fullchain.crt").is_file()
                && let Some(name) = p.file_name().and_then(|n| n.to_str())
            {
                issued.push(name.to_string());
            }
        }
    }
    issued.sort();
    SslStatus {
        ca_exists: crt.is_file(),
        ca_cert_path: crt.to_string_lossy().into_owned(),
        ca_key_exists: key.is_file(),
        ca_common_name: if ca_common_name.trim().is_empty() {
            "MIPO DevStack Local Root CA".to_string()
        } else {
            ca_common_name.trim().to_string()
        },
        issued_domains: issued,
    }
}

fn build_ca_params(common_name: &str) -> CertificateParams {
    let cn = if common_name.trim().is_empty() {
        "MIPO DevStack Local Root CA"
    } else {
        common_name.trim()
    };

    let mut params = CertificateParams::default();
    let mut dn = DistinguishedName::new();
    dn.push(DnType::CommonName, cn);
    dn.push(DnType::OrganizationName, "MIPO DevStack Local CA");
    params.distinguished_name = dn;
    params.is_ca = IsCa::Ca(BasicConstraints::Unconstrained);
    params.key_usages = vec![
        KeyUsagePurpose::DigitalSignature,
        KeyUsagePurpose::KeyCertSign,
        KeyUsagePurpose::CrlSign,
    ];
    params
}

pub fn ensure_root_ca(ws: &WorkspacePaths, common_name: &str) -> Result<(PathBuf, PathBuf), String> {
    let crt_path = ca_cert_path(ws);
    let key_path = ca_key_path(ws);
    if crt_path.is_file() && key_path.is_file() {
        return Ok((crt_path, key_path));
    }

    let params = build_ca_params(common_name);
    let ca_key = KeyPair::generate().map_err(|e| format!("CA keygen failed: {e}"))?;
    let ca_cert = params
        .self_signed(&ca_key)
        .map_err(|e| format!("CA self-sign failed: {e}"))?;

    fs::create_dir_all(&ws.certs_dir).map_err(|e| e.to_string())?;
    fs::write(&crt_path, ca_cert.pem()).map_err(|e| e.to_string())?;
    fs::write(&key_path, ca_key.serialize_pem()).map_err(|e| e.to_string())?;
    set_private_file_mode(&key_path);

    Ok((crt_path, key_path))
}

fn load_ca(ws: &WorkspacePaths, common_name: &str) -> Result<(Certificate, KeyPair), String> {
    let (_crt_path, key_path) = ensure_root_ca(ws, common_name)?;
    let key_pem = fs::read_to_string(&key_path).map_err(|e| e.to_string())?;
    let ca_key = KeyPair::from_pem(&key_pem).map_err(|e| format!("Invalid CA key: {e}"))?;
    let ca_cert = build_ca_params(common_name)
        .self_signed(&ca_key)
        .map_err(|e| format!("Failed to reconstruct CA issuer: {e}"))?;
    Ok((ca_cert, ca_key))
}

pub fn issue_site_cert(
    ws: &WorkspacePaths,
    domain: &str,
    aliases: &[String],
    ca_common_name: &str,
) -> Result<(PathBuf, PathBuf), String> {
    let (crt_path, key_path) = site_cert_paths(ws, domain)?;
    let (ca_cert, ca_key) = load_ca(ws, ca_common_name)?;

    let mut sans = vec![
        SanType::DnsName(
            domain
                .trim()
                .to_ascii_lowercase()
                .try_into()
                .map_err(|e| format!("Invalid SAN domain `{domain}`: {e}"))?,
        ),
    ];
    let wildcard = format!("*.{}", domain.trim().to_ascii_lowercase());
    if let Ok(dns) = wildcard.clone().try_into() {
        sans.push(SanType::DnsName(dns));
    }
    for alias in aliases {
        let a = alias.trim().to_ascii_lowercase();
        if is_valid_domain(&a)
            && let Ok(dns) = a.try_into()
        {
            sans.push(SanType::DnsName(dns));
        }
    }
    if let Ok(ip) = "127.0.0.1".parse::<IpAddr>() {
        sans.push(SanType::IpAddress(ip));
    }

    let mut params = CertificateParams::default();
    let mut dn = DistinguishedName::new();
    dn.push(DnType::CommonName, domain.trim());
    dn.push(DnType::OrganizationName, "MIPO DevStack Local Site");
    params.distinguished_name = dn;
    params.subject_alt_names = sans;
    params.is_ca = IsCa::NoCa;
    params.key_usages = vec![
        KeyUsagePurpose::DigitalSignature,
        KeyUsagePurpose::KeyEncipherment,
    ];
    params.extended_key_usages = vec![ExtendedKeyUsagePurpose::ServerAuth];

    let leaf_key = KeyPair::generate().map_err(|e| format!("Leaf keygen failed: {e}"))?;
    let leaf_cert = params
        .signed_by(&leaf_key, &ca_cert, &ca_key)
        .map_err(|e| format!("Leaf cert signing failed: {e}"))?;

    let ca_pem = fs::read_to_string(ca_cert_path(ws)).unwrap_or_default();
    let fullchain = format!("{}\n{}", leaf_cert.pem(), ca_pem);
    fs::write(&crt_path, fullchain).map_err(|e| e.to_string())?;
    fs::write(&key_path, leaf_key.serialize_pem()).map_err(|e| e.to_string())?;
    set_private_file_mode(&key_path);

    Ok((crt_path, key_path))
}

pub fn trust_root_ca(ws: &WorkspacePaths, common_name: &str) -> Result<String, String> {
    let (ca_crt, _) = ensure_root_ca(ws, common_name)?;
    trust_root_ca_os(&ca_crt)
}

pub fn export_root_ca(ws: &WorkspacePaths, common_name: &str, dst: &Path) -> Result<String, String> {
    let (ca_crt, _) = ensure_root_ca(ws, common_name)?;
    fs::copy(&ca_crt, dst).map_err(|e| e.to_string())?;
    Ok(dst.to_string_lossy().into_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn root_ca_and_san_leaf_cert_issue_cleanly() {
        let tmp = tempfile::tempdir().unwrap();
        let ws = WorkspacePaths::from_root(tmp.path().to_path_buf());
        let (crt, key) = issue_site_cert(
            &ws,
            "myapp.test",
            &["api.myapp.test".into()],
            "MIPO Test Root CA",
        )
        .unwrap();
        let crt_pem = fs::read_to_string(&crt).unwrap();
        let key_pem = fs::read_to_string(&key).unwrap();
        assert!(crt_pem.contains("BEGIN CERTIFICATE"));
        assert!(key_pem.contains("BEGIN ") && key_pem.contains("KEY-----"));

        let st = get_ssl_status(&ws, "MIPO Test Root CA");
        assert!(st.ca_exists);
        assert!(st.ca_key_exists);
        assert_eq!(st.issued_domains, vec!["myapp.test".to_string()]);
    }

    #[test]
    fn invalid_domain_is_rejected_before_cert_issue() {
        let tmp = tempfile::tempdir().unwrap();
        let ws = WorkspacePaths::from_root(tmp.path().to_path_buf());
        assert!(issue_site_cert(&ws, "../evil;rm", &[], "MIPO").is_err());
    }
}
