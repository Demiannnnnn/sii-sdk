//! Interchange flow against the simulator (INTER-01): receive an envelope from another taxpayer,
//! answer with its receipt and the commercial result, and sign the receipt of the goods.

use rsa::pkcs1v15::SigningKey;
use rsa::rand_core::OsRng;
use rsa::signature::{SignatureEncoding, Signer as _};
use rsa::{RsaPrivateKey, RsaPublicKey};
use sha1::Sha1;
use sii::intercambio::{
    CaratulaRespuesta, CodigoRecepcionDte as Dte, CodigoRecepcionEnvio as Envio, EnvioRecibido,
    EnvioRecibos, Recibo, RespuestaDte, ResultadoDte,
};
use sii::signature::{SignatureOptions, Signer, X509Certificate, verify_by_reference};
use sii::types::{ManualClock, Rut, parse_timestamp};
use sii_sim::{EscenarioIntercambio, envio_de_otro_contribuyente};

type TestResult<T = ()> = Result<T, Box<dyn std::error::Error>>;

struct TestSigner(RsaPrivateKey);

impl Signer for TestSigner {
    fn sign(&self, data: &[u8]) -> sii::Result<Vec<u8>> {
        Ok(SigningKey::<Sha1>::new(self.0.clone()).sign(data).to_vec())
    }
}

fn identity() -> TestResult<(TestSigner, X509Certificate)> {
    let key = RsaPrivateKey::new(&mut OsRng, 2048)?;
    let cert =
        X509Certificate::from_parts(vec![0x30, 0x03, 0x02, 0x01, 0x01], RsaPublicKey::from(&key));
    Ok((TestSigner(key), cert))
}

#[test]
fn full_interchange() -> TestResult {
    let clock = ManualClock::new(parse_timestamp("2026-12-21T10:00:00")?);
    let us = Rut::parse("77.777.777-7")?;
    let (their_key, their_cert) = identity()?;
    let (our_key, our_cert) = identity()?;
    let options = SignatureOptions::default();

    let file = envio_de_otro_contribuyente(
        EscenarioIntercambio::Conforme,
        us,
        &clock,
        &their_key,
        &their_cert,
    )?;
    let envio = EnvioRecibido::parse(&file)?;
    let caratula = CaratulaRespuesta::nueva(us, *envio.rut_emisor(), 1);

    let recepcion = envio.recepcion(us, "envio.xml", 1, &clock);
    assert_eq!(recepcion.estado(), Envio::Recibido);
    let receipt = RespuestaDte::recepcion_envio(caratula.clone(), recepcion)
        .firmar(&clock, &our_key, &our_cert, options)?;
    assert!(verify_by_reference(&receipt, "ResultadoEnvio")?);

    let results = envio
        .documentos()
        .iter()
        .map(|dte| ResultadoDte::aceptar(dte.documento().clone(), 1))
        .collect();
    let result = RespuestaDte::resultados(caratula.clone(), results)
        .firmar(&clock, &our_key, &our_cert, options)?;
    assert!(verify_by_reference(&result, "ResultadoEnvio")?);

    let receipts = envio
        .documentos()
        .iter()
        .map(|dte| Recibo {
            documento: dte.documento().clone(),
            recinto: "Bodega Ñuñoa".into(),
            rut_firma: us,
        })
        .collect();
    let goods =
        EnvioRecibos::nuevo(caratula, receipts).firmar(&clock, &our_key, &our_cert, options)?;
    for id in ["SetDteRecibidos", "R101T33", "R102T33"] {
        assert!(verify_by_reference(&goods, id)?, "{id}");
    }
    Ok(())
}

#[test]
fn each_problem_gets_its_code() -> TestResult {
    use EscenarioIntercambio as E;
    let clock = ManualClock::new(parse_timestamp("2026-12-21T10:00:00")?);
    let us = Rut::parse("77.777.777-7")?;
    let (key, cert) = identity()?;
    let cases = [
        (
            E::Conforme,
            Envio::Recibido,
            vec![Dte::Recibido, Dte::Recibido],
        ),
        (E::FirmaEnvioInvalida, Envio::ErrorFirma, vec![]),
        (E::OtroReceptor, Envio::RutReceptorNoCorresponde, vec![]),
        (
            E::FirmaDteInvalida,
            Envio::Recibido,
            vec![Dte::Recibido, Dte::ErrorFirma],
        ),
        (
            E::DteOtroReceptor,
            Envio::Recibido,
            vec![Dte::Recibido, Dte::ErrorRutReceptor],
        ),
        (
            E::DteRepetido,
            Envio::Recibido,
            vec![Dte::Recibido, Dte::Repetido],
        ),
    ];
    for (scenario, envelope_code, document_codes) in cases {
        let file = envio_de_otro_contribuyente(scenario, us, &clock, &key, &cert)?;
        let recepcion = EnvioRecibido::parse(&file)?.recepcion(us, "envio.xml", 1, &clock);
        assert_eq!(recepcion.estado(), envelope_code, "{scenario:?}");
        let codes: Vec<_> = recepcion
            .documentos()
            .iter()
            .map(|(_, code)| *code)
            .collect();
        assert_eq!(codes, document_codes, "{scenario:?}");
    }
    Ok(())
}
