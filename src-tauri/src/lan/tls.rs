//! TLS pieces shared by LAN features whose peers present certificates no public CA
//! signed: library transfer (ephemeral self-signed) and Cast devices (Google's
//! private device CA).
use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
use rustls::crypto::{
    verify_tls12_signature, verify_tls13_signature, CryptoProvider, WebPkiSupportedAlgorithms,
};
use rustls::pki_types::{CertificateDer, ServerName, UnixTime};
use rustls::{DigitallySignedStruct, Error as TlsError, SignatureScheme};

/// Accepts any certificate chain but still verifies the handshake signatures, so
/// the peer must hold the private key for the certificate it sent.
///
/// This gives encryption and integrity, not identity. Callers must establish trust
/// some other way, or accept that they cannot: library transfer confirms the peer
/// with a channel-bound one-use PAKE; Cast has no sender-verifiable identity at all
/// (see the threat model in `docs/chromecast-casting.md`).
#[derive(Debug)]
pub struct SignatureOnlyVerifier {
    supported: WebPkiSupportedAlgorithms,
}

impl SignatureOnlyVerifier {
    /// Uses the provider's own signature algorithms, e.g. ring's RSA and ECDSA set.
    pub fn new(provider: &CryptoProvider) -> Self {
        Self {
            supported: provider.signature_verification_algorithms,
        }
    }
}

impl ServerCertVerifier for SignatureOnlyVerifier {
    fn verify_server_cert(
        &self,
        _end_entity: &CertificateDer<'_>,
        _intermediates: &[CertificateDer<'_>],
        _server_name: &ServerName<'_>,
        _ocsp_response: &[u8],
        _now: UnixTime,
    ) -> Result<ServerCertVerified, TlsError> {
        Ok(ServerCertVerified::assertion())
    }

    fn verify_tls12_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, TlsError> {
        verify_tls12_signature(message, cert, dss, &self.supported)
    }

    fn verify_tls13_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, TlsError> {
        verify_tls13_signature(message, cert, dss, &self.supported)
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        self.supported.supported_schemes()
    }
}
