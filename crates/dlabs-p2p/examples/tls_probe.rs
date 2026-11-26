//! Diagnose relay/pkarr TLS failures: connect with iroh's own CA config and dump every certificate the server presents.
//! Usage: cargo run --example tls_probe -- [host ...]

use std::sync::Arc;

use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
use rustls::pki_types::{CertificateDer, ServerName, UnixTime};
use rustls::{DigitallySignedStruct, SignatureScheme};
use tokio::net::TcpStream;
use tokio_rustls::TlsConnector;

#[derive(Debug)]
struct Dump {
    inner: Arc<dyn ServerCertVerifier>,
    host: String,
}

impl ServerCertVerifier for Dump {
    fn verify_server_cert(
        &self,
        end_entity: &CertificateDer<'_>,
        intermediates: &[CertificateDer<'_>],
        server_name: &ServerName<'_>,
        ocsp: &[u8],
        now: UnixTime,
    ) -> Result<ServerCertVerified, rustls::Error> {
        for (i, c) in std::iter::once(end_entity).chain(intermediates).enumerate() {
            let path = format!("/tmp/probe-{}-{i}.der", self.host);
            std::fs::write(&path, c.as_ref()).ok();
            println!("  cert[{i}] {} bytes -> {path}", c.len());
        }
        let res = self
            .inner
            .verify_server_cert(end_entity, intermediates, server_name, ocsp, now);
        println!("  verify: {res:?}");
        res
    }

    fn verify_tls12_signature(
        &self,
        m: &[u8],
        c: &CertificateDer<'_>,
        d: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        self.inner.verify_tls12_signature(m, c, d)
    }

    fn verify_tls13_signature(
        &self,
        m: &[u8],
        c: &CertificateDer<'_>,
        d: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        self.inner.verify_tls13_signature(m, c, d)
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        self.inner.supported_verify_schemes()
    }
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let mut hosts: Vec<String> = std::env::args().skip(1).collect();
    if hosts.is_empty() {
        hosts = vec!["usw1-1.relay.n0.iroh.link".into(), "dns.iroh.link".into()];
    }
    let provider = iroh::tls::default_provider();
    for host in hosts {
        let inner = iroh::tls::CaTlsConfig::default().server_cert_verifier(provider.clone())?;
        let config = rustls::ClientConfig::builder_with_provider(provider.clone())
            .with_safe_default_protocol_versions()?
            .dangerous()
            .with_custom_certificate_verifier(Arc::new(Dump {
                inner,
                host: host.clone(),
            }))
            .with_no_client_auth();
        println!("== {host}");
        let tcp = TcpStream::connect((host.as_str(), 443)).await?;
        println!("  peer {}", tcp.peer_addr()?);
        let name = ServerName::try_from(host.clone())?;
        match TlsConnector::from(Arc::new(config))
            .connect(name, tcp)
            .await
        {
            Ok(_) => println!("  handshake ok"),
            Err(e) => println!("  handshake error: {e}"),
        }
    }
    Ok(())
}
