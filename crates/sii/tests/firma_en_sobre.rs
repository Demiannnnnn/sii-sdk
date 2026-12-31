//! Tests for FIX-12: signatures as an independent XML processor computes them, and documents with
//! accents from the stamp to the upload.

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD as BASE64;
use rsa::pkcs1v15::SigningKey;
use rsa::rand_core::OsRng;
use rsa::signature::{SignatureEncoding, Signer as _};
use rsa::{RsaPrivateKey, RsaPublicKey};
use sha1::{Digest as _, Sha1};
use sii::auth::Token;
use sii::codes::{Ambiente, TipoDte};
use sii::signature::{SignatureOptions, Signer, X509Certificate, sign_dte, sign_targeting_before};
use sii::transport::{MemoryTransport, Response};
use sii::types::Rut;
use sii::{SiiClient, verify, verify_by_reference};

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

/// Digest of the last signature in the document: the one of the envelope.
fn envelope_digest(xml: &str) -> TestResult<String> {
    let (_, tail) = xml.rsplit_once("<DigestValue>").ok_or("digest")?;
    Ok(tail.split_once('<').ok_or("digest")?.0.to_string())
}

#[test]
fn envelope_digest_covers_inherited_namespaces_and_inner_signatures() -> TestResult {
    let (signer, cert) = identity()?;
    let inner = "<Signature xmlns=\"http://www.w3.org/2000/09/xmldsig#\">x</Signature>";
    let xml = format!(
        "<EnvioDTE xmlns=\"http://www.sii.cl/SiiDte\" xmlns:xsi=\"urn:xsi\" version=\"1.0\"><SetDTE ID=\"SetDoc\"><DTE xmlns=\"http://www.sii.cl/SiiDte\"><Documento ID=\"F1\"/>{inner}</DTE></SetDTE></EnvioDTE>"
    );
    let xml_signed = String::from_utf8(sign_targeting_before(
        xml.as_bytes(),
        "SetDoc",
        "</EnvioDTE>",
        &signer,
        &cert,
        SignatureOptions::default(),
    )?)?;

    // Written by hand from REC-xml-c14n-20010315, not taken from the implementation.
    let canonical = format!(
        "<SetDTE xmlns=\"http://www.sii.cl/SiiDte\" xmlns:xsi=\"urn:xsi\" ID=\"SetDoc\"><DTE><Documento ID=\"F1\"></Documento>{inner}</DTE></SetDTE>"
    );
    assert_eq!(
        envelope_digest(&xml_signed)?,
        BASE64.encode(Sha1::digest(canonical.as_bytes()))
    );
    assert!(verify_by_reference(xml_signed.as_bytes(), "SetDoc")?);
    Ok(())
}

#[test]
fn signed_dte_declares_its_namespaces_and_verifies_inside_and_outside() -> TestResult {
    let (signer, cert) = identity()?;
    let xml_signed = String::from_utf8(sign_dte(
        include_bytes!("fixtures/dte-33.xml"),
        &signer,
        &cert,
    )?)?;
    assert!(xml_signed.contains(
        "<DTE xmlns=\"http://www.sii.cl/SiiDte\" xmlns:xsi=\"http://www.w3.org/2001/XMLSchema-instance\" version=\"1.0\">"
    ));
    assert!(verify(xml_signed.as_bytes())?);
    let dte = xml_signed
        .get(xml_signed.find("<DTE").ok_or("dte")?..)
        .ok_or("dte")?;
    let envelope = format!(
        "<EnvioDTE xmlns=\"http://www.sii.cl/SiiDte\" xmlns:xsi=\"http://www.w3.org/2001/XMLSchema-instance\"><SetDTE ID=\"SetDoc\">{dte}</SetDTE></EnvioDTE>"
    );
    assert!(verify_by_reference(envelope.as_bytes(), "F60T33")?);
    Ok(())
}

#[test]
fn a_repeated_id_is_never_accepted() -> TestResult {
    let (signer, cert) = identity()?;
    let xml = "<DTE version=\"1.0\"><Documento ID=\"F1\"><A/></Documento></DTE>";
    let xml_signed = String::from_utf8(sign_dte(xml.as_bytes(), &signer, &cert)?)?;
    let wrapped = xml_signed.replacen(
        "<Documento ID=\"F1\">",
        "<X ID=\"F1\"/><Documento ID=\"F1\">",
        1,
    );
    assert!(!verify(wrapped.as_bytes())?);
    Ok(())
}

#[test]
fn upload_converts_to_the_declared_encoding() -> TestResult {
    let transport = MemoryTransport::new();
    transport.set_fallback(Response::new(
        200,
        b"<RECEPCIONDTE><STATUS>0</STATUS><TRACKID>1</TRACKID></RECEPCIONDTE>".to_vec(),
    ));
    let client = SiiClient::new(Ambiente::Certificacion, &transport);
    let rut = Rut::parse("76.086.428-5")?;
    let xml = "<?xml version=\"1.0\" encoding=\"ISO-8859-1\"?><EnvioDTE><SetDTE>PEÑA</SetDTE><Signature>x</Signature></EnvioDTE>";
    client.enviar_raw(rut, rut, xml.as_bytes(), &Token::new("T"))?;
    let requests = transport.requests();
    let body = &requests.last().ok_or("request")?.body;
    assert!(body.windows(4).any(|w| w == b"PE\xD1A"));
    Ok(())
}

#[test]
fn documents_with_accents_can_be_stamped_and_signed() -> TestResult {
    use sii::dte::{Detalle, Dte, Emisor, Receptor};
    use sii::types::{ManualClock, Monto, parse_timestamp};

    let caf = sii::Caf::parse(include_bytes!("fixtures/caf-33.xml"))?;
    let (folio, _) = caf.rango();
    let dte = Dte::factura_afecta()
        .folio(folio)
        .fch_emis_str("2026-12-20")?
        .emisor(Emisor::new(
            *caf.emisor_rut(),
            "EMPRESA DE PRUEBA SPA",
            "VENTAS",
            465_900,
            "CALLE FALSA 123",
            "SANTIAGO",
        ))
        .receptor(Receptor::new(
            Rut::parse("77.777.777-7")?,
            "PEÑA E HIJOS",
            "SERVICIOS",
            "CALLE COMERCIAL 567",
            "ÑUÑOA",
        ))
        .item(
            Detalle::new(1, "Café — tostado", Monto::from_pesos(1_000))
                .qty(1)
                .prc(Monto::from_pesos(1_000)),
        )
        .build()?;
    let clock = ManualClock::new(parse_timestamp("2026-12-21T10:00:00")?);
    let stamped = dte.timbrar(&caf, folio, &clock)?;
    let (signer, cert) = identity()?;
    let dte_xml = sign_dte(&stamped.to_xml()?, &signer, &cert)?;
    assert!(verify(&dte_xml)?);

    let mut envio = sii::EnvioDte::nuevo(
        *caf.emisor_rut(),
        *caf.emisor_rut(),
        sii::dte::parse_date("2026-01-15")?,
        0,
    );
    envio.agregar(TipoDte::FacturaAfecta, &dte_xml)?;
    let xml = envio.firmar(&clock, &signer, &cert, SignatureOptions::default())?;
    let sent = sii::codificar_iso_8859_1(&xml);
    // The stamp reaches the receiver with the same bytes that were signed.
    let ted = stamped.ted().raw_ted();
    assert!(sent.windows(ted.len()).any(|w| w == ted));
    let received = sii::EnvioRecibido::parse(&sent)?;
    let received = received.documentos().first().ok_or("document")?;
    assert_eq!(received.ted()?.raw_ted(), ted);
    Ok(())
}
