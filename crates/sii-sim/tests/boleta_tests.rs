//! The simulated boleta service (TASK-BOLETA-01): own token, JSON answers.

use rsa::pkcs1v15::SigningKey;
use rsa::rand_core::OsRng;
use rsa::signature::{SignatureEncoding, Signer as _};
use rsa::{RsaPrivateKey, RsaPublicKey};
use sha1::Sha1;
use sii::signature::{Signer, X509Certificate};
use sii::types::Rut;
use sii::{Ambiente, BoletaClient, Error, SiiClient, TokenBoleta};
use sii_sim::{Scenario, SiiSimulator};

type TestResult = std::result::Result<(), Box<dyn std::error::Error>>;

const ENVIO: &[u8] =
    b"<EnvioBOLETA><SetDTE ID=\"SetDoc\"></SetDTE><Signature>x</Signature></EnvioBOLETA>";

struct TestSigner(RsaPrivateKey);

impl Signer for TestSigner {
    fn sign(&self, data: &[u8]) -> sii::Result<Vec<u8>> {
        let key = SigningKey::<Sha1>::new(self.0.clone());
        Ok(key.sign(data).to_vec())
    }
}

fn identity() -> Result<(TestSigner, X509Certificate), Box<dyn std::error::Error>> {
    let key = RsaPrivateKey::new(&mut OsRng, 2048)?;
    let cert =
        X509Certificate::from_parts(vec![0x30, 0x03, 0x02, 0x01, 0x01], RsaPublicKey::from(&key));
    Ok((TestSigner(key), cert))
}

#[test]
fn sends_an_envelope_and_reads_its_status() -> TestResult {
    let sim = SiiSimulator::new();
    let client = BoletaClient::new(Ambiente::Certificacion, &sim);
    let (signer, cert) = identity()?;
    let rut = Rut::parse("76.086.428-5")?;

    let token = client.obtener_token(&signer, &cert)?;
    let resultado = client.enviar_raw(rut, rut, ENVIO, &token)?;
    let track_id = resultado.track_id().ok_or("must be received")?;
    assert!(client.estado(rut, track_id, &token)?.estado.is_aceptado());

    sim.set_scenario(Scenario::Rechazado);
    let status = client.estado(rut, track_id, &token)?;
    assert!(status.estado.is_rechazado());
    assert_eq!(status.observadas.len(), 1);

    sim.set_scenario(Scenario::UploadRechazado);
    assert!(client.enviar_raw(rut, rut, ENVIO, &token)?.is_rechazado());
    Ok(())
}

#[test]
fn the_token_of_invoices_is_refused() -> TestResult {
    let sim = SiiSimulator::new();
    let (signer, cert) = identity()?;
    let rut = Rut::parse("76.086.428-5")?;

    let invoices = SiiClient::new(Ambiente::Certificacion, &sim).obtener_token(&signer, &cert)?;
    let result = BoletaClient::new(Ambiente::Certificacion, &sim).enviar_raw(
        rut,
        rut,
        ENVIO,
        &TokenBoleta::new(invoices.as_str()),
    );
    assert!(matches!(result, Err(Error::Auth(_))));
    assert_eq!(sim.uploads(), [] as [sii_sim::SimulatedUpload; 0]);
    Ok(())
}
