//! Integration tests for the interchange between taxpayers (INTER-01).
//!
//! The fixtures hold each answer without its signatures and are compared byte by byte. Their
//! structure follows `formato_ic.pdf` and `desc_19983.pdf` of the SII.

use rsa::pkcs1v15::SigningKey;
use rsa::rand_core::OsRng;
use rsa::signature::{SignatureEncoding, Signer as _};
use rsa::{RsaPrivateKey, RsaPublicKey};
use sha1::Sha1;
use sii::codes::TipoDte;
use sii::dte::{Detalle, Dte, Emisor, Receptor, parse_date};
use sii::intercambio::{
    CaratulaRespuesta, CodigoRecepcionDte, CodigoRecepcionEnvio, DocumentoRef, EnvioRecibido,
    EnvioRecibos, EstadoFirma, RecepcionEnvio, Recibo, RespuestaDte, ResultadoDte,
};
use sii::signature::{SignatureOptions, Signer, X509Certificate, sign_dte, verify_by_reference};
use sii::types::{ManualClock, Monto, Rut, parse_timestamp};
use sii::{EnvioDte, Error, codificar_iso_8859_1, verify};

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

fn clock() -> TestResult<ManualClock> {
    Ok(ManualClock::new(parse_timestamp("2026-12-21T10:00:00")?))
}

fn us() -> TestResult<Rut> {
    Ok(Rut::parse("77.777.777-7")?)
}

fn issuer() -> TestResult<Rut> {
    Ok(Rut::parse("76.086.428-5")?)
}

fn invoice(folio: u64) -> TestResult<Dte> {
    Ok(Dte::factura_afecta()
        .folio(folio)
        .fch_emis_str("2026-12-20")?
        .emisor(Emisor::new(
            issuer()?,
            "PEÑA & HIJOS SPA",
            "VENTAS",
            465_900,
            "CALLE FALSA 123",
            "ÑUÑOA",
        ))
        .receptor(Receptor::new(
            us()?,
            "CLIENTE DE PRUEBAS SA",
            "SERVICIOS",
            "CALLE COMERCIAL 567",
            "PROVIDENCIA",
        ))
        .item(
            Detalle::new(1, "Café molido", Monto::from_pesos(100_000))
                .qty(1)
                .prc(Monto::from_pesos(100_000)),
        )
        .build()?)
}

fn envelope(signer: &TestSigner, cert: &X509Certificate) -> TestResult<String> {
    let mut envio =
        EnvioDte::nuevo(issuer()?, issuer()?, parse_date("2026-01-15")?, 0).con_receptor(us()?);
    for folio in [101, 102] {
        let dte_xml = sign_dte(&invoice(folio)?.to_xml()?, signer, cert)?;
        envio.agregar(TipoDte::FacturaAfecta, &dte_xml)?;
    }
    let env_xml = envio.firmar(&clock()?, signer, cert, SignatureOptions::default())?;
    Ok(String::from_utf8(env_xml)?)
}

fn document(folio: u64) -> TestResult<DocumentoRef> {
    Ok(DocumentoRef {
        tipo: 33,
        folio,
        fch_emis: parse_date("2026-12-20")?,
        rut_emisor: issuer()?,
        rut_receptor: us()?,
        monto_total: Monto::from_pesos(119_000),
    })
}

/// Removes every `<Signature>` to compare with a fixture.
fn without_signatures(xml: &[u8]) -> TestResult<String> {
    let mut rest = std::str::from_utf8(xml)?;
    let mut out = String::new();
    while let Some((before, after)) = rest.split_once("<Signature ") {
        out.push_str(before);
        rest = after.split_once("</Signature>").ok_or("open signature")?.1;
    }
    out.push_str(rest);
    Ok(out)
}

#[test]
fn reads_an_envelope_in_both_encodings() -> TestResult {
    let (signer, cert) = identity()?;
    let utf8 = envelope(&signer, &cert)?;
    let latin = codificar_iso_8859_1(utf8.as_bytes());
    assert!(latin.windows(4).any(|w| w == b"PE\xD1A"));

    for xml in [utf8.as_bytes(), latin.as_slice()] {
        let envio = EnvioRecibido::parse(xml)?;
        assert_eq!(envio.id(), "SetDoc");
        assert_eq!(*envio.rut_emisor(), issuer()?);
        assert_eq!(*envio.rut_receptor(), us()?);
        assert_eq!(envio.fch_resol(), parse_date("2026-01-15")?);
        assert_eq!(envio.nro_resol(), 0);
        assert_eq!(envio.tmst_firma(), "2026-12-21T10:00:00");
        assert_eq!(envio.digest().map(str::len), Some(28));
        assert_eq!(envio.firma(), EstadoFirma::Valida);
        assert_eq!(envio.documentos().len(), 2);
        let first = envio.documentos().first().ok_or("document")?;
        assert_eq!(*first.documento(), document(101)?);
        assert_eq!(first.documento().tipo_dte(), Some(TipoDte::FacturaAfecta));
        assert_eq!(first.razon_social_emisor(), "PEÑA & HIJOS SPA");
        assert_eq!(first.firma(), EstadoFirma::Valida);
        assert!(first.ted().is_err(), "this invoice has no stamp");
        // The document stays valid once extracted from the envelope.
        assert!(verify(first.xml().as_bytes())?);
    }
    Ok(())
}

#[test]
fn accepts_documents_signed_before_entering_the_envelope() -> TestResult {
    // Many issuers sign a `<DTE>` that declares only the default namespace.
    let (signer, cert) = identity()?;
    let xml = String::from_utf8(invoice(101)?.to_xml()?)?.replacen(
        "<DTE ",
        "<DTE xmlns=\"http://www.sii.cl/SiiDte\" ",
        1,
    );
    let dte_xml = sign_dte(xml.as_bytes(), &signer, &cert)?;
    assert!(!String::from_utf8_lossy(&dte_xml).contains("xmlns:xsi"));
    let mut envio =
        EnvioDte::nuevo(issuer()?, issuer()?, parse_date("2026-01-15")?, 0).con_receptor(us()?);
    envio.agregar(TipoDte::FacturaAfecta, &dte_xml)?;
    let xml = envio.firmar(&clock()?, &signer, &cert, SignatureOptions::default())?;

    let envio = EnvioRecibido::parse(&xml)?;
    assert_eq!(envio.firma(), EstadoFirma::Valida);
    assert!(
        envio
            .documentos()
            .iter()
            .all(|dte| dte.firma() == EstadoFirma::Valida)
    );
    Ok(())
}

#[test]
fn any_change_invalidates_only_what_it_touches() -> TestResult {
    let (signer, cert) = identity()?;
    let xml = envelope(&signer, &cert)?;

    let cover = EnvioRecibido::parse(xml.replace("<NroResol>0<", "<NroResol>1<").as_bytes())?;
    assert_eq!(cover.firma(), EstadoFirma::Invalida);
    assert!(
        cover
            .documentos()
            .iter()
            .all(|dte| dte.firma() == EstadoFirma::Valida)
    );
    assert_eq!(cover.evaluar(us()?), CodigoRecepcionEnvio::ErrorFirma);

    // Changing a document also breaks the envelope that contains it.
    let changed = xml.replacen("Café molido", "Café en grano", 1);
    let changed = EnvioRecibido::parse(changed.as_bytes())?;
    assert_eq!(changed.firma(), EstadoFirma::Invalida);
    let states: Vec<_> = changed
        .documentos()
        .iter()
        .map(sii::DteRecibido::firma)
        .collect();
    assert_eq!(states, [EstadoFirma::Invalida, EstadoFirma::Valida]);

    // Even the signature of an inner document is part of what the envelope signs.
    let (before, after) = xml.split_once("<SignatureValue>").ok_or("signature")?;
    let first = after.chars().next().ok_or("value")?;
    let other = if first == 'A' { "B" } else { "A" };
    let tampered = format!(
        "{before}<SignatureValue>{other}{}",
        after.get(1..).ok_or("value")?
    );
    assert_eq!(
        EnvioRecibido::parse(tampered.as_bytes())?.firma(),
        EstadoFirma::Invalida
    );
    Ok(())
}

#[test]
fn a_signature_of_something_else_does_not_count() -> TestResult {
    let (signer, cert) = identity()?;
    let xml = envelope(&signer, &cert)?;
    // Take the envelope signature away: the inner ones are valid, but none signs the `SetDTE`.
    let (content, _) = xml.rsplit_once("<Signature ").ok_or("signature")?;
    let unsigned = format!("{content}</EnvioDTE>");
    let envio = EnvioRecibido::parse(unsigned.as_bytes())?;
    assert_eq!(envio.firma(), EstadoFirma::Ausente);

    // Put the one of the first document in its place.
    let start = xml.find("<Signature ").ok_or("signature")?;
    let end = xml.find("</Signature>").ok_or("signature")? + "</Signature>".len();
    let inner = xml.get(start..end).ok_or("signature")?;
    let swapped = format!("{content}{inner}</EnvioDTE>");
    let envio = EnvioRecibido::parse(swapped.as_bytes())?;
    assert_eq!(envio.firma(), EstadoFirma::Invalida);
    Ok(())
}

#[test]
fn files_that_are_not_an_envelope_are_errors_not_panics() -> TestResult {
    let (signer, cert) = identity()?;
    let xml = envelope(&signer, &cert)?;
    let half = xml.get(..1500).ok_or("half")?;
    let empty_set = "<EnvioDTE><SetDTE ID=\"a\"><Caratula/></SetDTE></EnvioDTE>";
    for bad in ["", "hola", "<EnvioBOLETA/>", "<EnvioDTE/>", empty_set, half] {
        assert!(matches!(
            EnvioRecibido::parse(bad.as_bytes()),
            Err(Error::Xml(_))
        ));
    }
    Ok(())
}

#[test]
fn receipt_has_the_code_of_each_document() -> TestResult {
    let (signer, cert) = identity()?;
    let xml = envelope(&signer, &cert)?;
    let envio = EnvioRecibido::parse(xml.as_bytes())?;

    let recepcion = envio
        .recepcion(us()?, "envio.xml", 7, &clock()?)
        .con_estado_dte(33, 102, CodigoRecepcionDte::Repetido);
    assert_eq!(recepcion.estado(), CodigoRecepcionEnvio::Recibido);
    let codes: Vec<_> = recepcion
        .documentos()
        .iter()
        .map(|(_, c)| c.code())
        .collect();
    assert_eq!(codes, [0, 4]);
    let answer = RespuestaDte::recepcion_envio(
        CaratulaRespuesta::nueva(us()?, issuer()?, 1),
        recepcion.clone(),
    )
    .firmar(&clock()?, &signer, &cert, SignatureOptions::default())?;
    let text = String::from_utf8(answer.clone())?;
    assert!(text.contains(&format!(
        "<Digest>{}</Digest>",
        envio.digest().ok_or("digest")?
    )));
    assert!(text.contains("<NroDTE>2</NroDTE><RecepcionDTE><TipoDTE>33</TipoDTE><Folio>101<"));
    assert!(verify_by_reference(&answer, "ResultadoEnvio")?);
    assert!(!verify_by_reference(
        text.replace("<EstadoRecepEnv>0<", "<EstadoRecepEnv>1<")
            .as_bytes(),
        "ResultadoEnvio"
    )?);

    // A rejected envelope does not answer for its documents.
    let repeated = recepcion.con_estado(CodigoRecepcionEnvio::Repetido);
    assert_eq!(repeated.documentos(), []);
    let other = Rut::parse("12.345.678-5")?;
    let foreign = envio.recepcion(other, "envio.xml", 8, &clock()?);
    assert_eq!(
        foreign.estado(),
        CodigoRecepcionEnvio::RutReceptorNoCorresponde
    );
    assert_eq!(foreign.documentos(), []);
    Ok(())
}

#[test]
fn unreadable_file_receipt_matches_the_fixture() -> TestResult {
    let recepcion = RecepcionEnvio::ilegible(issuer()?, us()?, "envio.xml", 7, &clock()?);
    let mut caratula = CaratulaRespuesta::nueva(us()?, issuer()?, 1);
    caratula.nombre_contacto = Some("Persona de Prueba".into());
    caratula.mail_contacto = Some("persona@example.com".into());
    let answer = RespuestaDte::recepcion_envio(caratula, recepcion);
    let fixture = include_str!("fixtures/respuesta-recepcion.xml");
    assert_eq!(String::from_utf8(answer.to_xml(&clock()?)?)?, fixture);

    let (signer, cert) = identity()?;
    let answer_xml = answer.firmar(&clock()?, &signer, &cert, SignatureOptions::default())?;
    assert_eq!(without_signatures(&answer_xml)?, fixture);
    assert!(verify_by_reference(&answer_xml, "ResultadoEnvio")?);
    Ok(())
}

#[test]
fn commercial_results_match_the_fixture() -> TestResult {
    let caratula = CaratulaRespuesta::nueva(us()?, issuer()?, 2);
    let answer = RespuestaDte::resultados(
        caratula.clone(),
        vec![
            ResultadoDte::aceptar(document(101)?, 7),
            ResultadoDte::rechazar(
                document(102)?,
                7,
                "Falta la orden de compra & el precio no calza",
            ),
        ],
    );
    let fixture = include_str!("fixtures/respuesta-resultado.xml");
    assert_eq!(String::from_utf8(answer.to_xml(&clock()?)?)?, fixture);

    for bad in [
        vec![],
        vec![ResultadoDte::rechazar(document(101)?, 7, "  ")],
        vec![ResultadoDte::aceptar_con_discrepancias(
            document(101)?,
            7,
            "x".repeat(257),
        )],
    ] {
        let answer = RespuestaDte::resultados(caratula.clone(), bad);
        assert!(matches!(
            answer.to_xml(&clock()?),
            Err(Error::DteValidation(_))
        ));
    }
    Ok(())
}

#[test]
fn accents_travel_as_iso_8859_1_and_the_signature_stays_valid() -> TestResult {
    let (signer, cert) = identity()?;
    let answer = RespuestaDte::resultados(
        CaratulaRespuesta::nueva(us()?, issuer()?, 3),
        vec![ResultadoDte::rechazar(
            document(101)?,
            7,
            "No llegó el año completo — 3 €",
        )],
    )
    .firmar(&clock()?, &signer, &cert, SignatureOptions::default())?;
    assert!(answer.windows(6).any(|w| w == b"lleg\xF3 "));
    assert!(answer.windows(7).any(|w| w == b"&#8364;"));
    assert!(verify_by_reference(&answer, "ResultadoEnvio")?);
    Ok(())
}

#[test]
fn receipts_of_goods_match_the_fixture_and_each_one_is_signed() -> TestResult {
    let (signer, cert) = identity()?;
    let recibo = Recibo {
        documento: document(101)?,
        recinto: "Bodega central".into(),
        rut_firma: Rut::parse("12.345.678-5")?,
    };
    let caratula = CaratulaRespuesta::nueva(us()?, issuer()?, 4);
    let sign = |recibos: Vec<Recibo>| {
        EnvioRecibos::nuevo(caratula.clone(), recibos).firmar(
            &parse_timestamp("2026-12-21T10:00:00")?,
            &signer,
            &cert,
            SignatureOptions::default(),
        )
    };

    let receipts_xml = sign(vec![recibo.clone()])?;
    assert_eq!(
        without_signatures(&receipts_xml)?,
        include_str!("fixtures/envio-recibos.xml")
    );
    assert!(verify_by_reference(&receipts_xml, "SetDteRecibidos")?);
    assert!(verify_by_reference(&receipts_xml, "R101T33")?);
    // The receipt also verifies on its own.
    let text = String::from_utf8(receipts_xml)?;
    let start = text.find("<Recibo ").ok_or("receipt")?;
    let end = text.find("</Recibo>").ok_or("receipt")? + "</Recibo>".len();
    assert!(verify(text.get(start..end).ok_or("receipt")?.as_bytes())?);

    let mut credit_note = recibo.clone();
    credit_note.documento.tipo = 61;
    let mut nowhere = recibo.clone();
    nowhere.recinto = String::new();
    for bad in [
        vec![],
        vec![credit_note],
        vec![nowhere],
        vec![recibo.clone(), recibo],
    ] {
        assert!(matches!(sign(bad), Err(Error::DteValidation(_))));
    }
    Ok(())
}
