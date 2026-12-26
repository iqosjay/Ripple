//! Use a dedicated trust store for a self-hosted Ripple endpoint.

use std::{io, sync::Arc};
#[cfg(not(target_os = "android"))]
use tokio_rustls::rustls::crypto::aws_lc_rs as backend;
#[cfg(target_os = "android")]
use tokio_rustls::rustls::crypto::ring as backend;

use tokio_rustls::rustls::{
    crypto::CryptoProvider,
    pki_types::{pem::PemObject, CertificateDer, PrivateKeyDer},
    version::TLS13,
    ClientConfig, RootCertStore, ServerConfig,
};

fn provider() -> Arc<CryptoProvider> {
    let mut provider = backend::default_provider();
    provider.cipher_suites = vec![backend::cipher_suite::TLS13_AES_256_GCM_SHA384];
    Arc::new(provider)
}

fn invalid(reason: &'static str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, reason)
}

pub fn server_config(cert_pem: &[u8], key_pem: &[u8]) -> io::Result<ServerConfig> {
    let chain = CertificateDer::pem_slice_iter(cert_pem)
        .collect::<Result<Vec<_>, _>>()
        .map_err(|_| invalid("invalid certificate chain"))?;
    if chain.is_empty() {
        return Err(invalid("empty certificate chain"));
    }
    let key = PrivateKeyDer::from_pem_slice(key_pem)
        .map_err(|_| invalid("expected an unencrypted PEM private key"))?;
    ServerConfig::builder_with_provider(provider())
        .with_protocol_versions(&[&TLS13])
        .map_err(|_| invalid("TLS 1.3 is unavailable"))?
        .with_no_client_auth()
        .with_single_cert(chain, key)
        .map_err(|_| invalid("invalid server certificate or mismatched key"))
}

pub fn client_config(ca_pem: &[u8]) -> io::Result<ClientConfig> {
    // A PEM parser can otherwise skip a private key or unrelated blocks in a bundle.
    let pem = std::str::from_utf8(ca_pem)
        .map_err(|_| invalid("expected an ASCII CA certificate"))?
        .trim();
    let body = pem
        .strip_prefix("-----BEGIN CERTIFICATE-----")
        .and_then(|text| text.strip_suffix("-----END CERTIFICATE-----"))
        .ok_or_else(|| invalid("expected exactly one CA certificate"))?;
    if !body.bytes().all(|b| {
        b.is_ascii_alphanumeric() || b.is_ascii_whitespace() || matches!(b, b'+' | b'/' | b'=')
    }) {
        return Err(invalid("invalid PEM data or multiple certificates"));
    }
    let mut certificates = CertificateDer::pem_slice_iter(pem.as_bytes());
    let ca = certificates
        .next()
        .transpose()
        .map_err(|_| invalid("invalid CA certificate"))?
        .ok_or_else(|| invalid("missing CA certificate"))?;
    if certificates.next().is_some() {
        return Err(invalid("expected exactly one CA certificate"));
    }
    let mut roots = RootCertStore::empty();
    roots
        .add(ca)
        .map_err(|_| invalid("invalid CA certificate"))?;
    Ok(ClientConfig::builder_with_provider(provider())
        .with_protocol_versions(&[&TLS13])
        .map_err(|_| invalid("TLS 1.3 is unavailable"))?
        .with_root_certificates(roots)
        .with_no_client_auth())
}
