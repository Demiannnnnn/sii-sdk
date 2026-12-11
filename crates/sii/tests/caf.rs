//! Integration tests for CAF parsing, validation, and TED signing (CAF-01).

use rsa::RsaPublicKey;
use rsa::pkcs1::DecodeRsaPublicKey;
use rsa::pkcs1v15::VerifyingKey;
use rsa::signature::Verifier;
use sha1::Sha1;
use sii::caf::Caf;
use sii::codes::TipoDte;
use sii::error::Error;
use std::path::{Path, PathBuf};

fn find_fixture_path(filename: &str) -> PathBuf {
    let candidate1 = Path::new("tests/fixtures").join(filename);
    if candidate1.exists() {
        return candidate1;
    }
    Path::new("crates/sii/tests/fixtures").join(filename)
}

#[test]
fn test_fixture_caf_33_parse_and_fields() {
    let xml_path = find_fixture_path("caf-33.xml");
    let xml_bytes = std::fs::read(&xml_path).expect("read caf-33.xml");

    let caf = Caf::parse(&xml_bytes).expect("parse CAF");
    assert_eq!(caf.rango(), (1, 100));
    assert_eq!(caf.tipo(), TipoDte::FacturaAfecta);
    assert_eq!(caf.emisor_rut().to_string(), "76086428-5");
    assert_eq!(caf.razon_social(), "EMPRESA DE PRUEBA SPA");
    assert_eq!(caf.fecha_autorizacion(), "2026-01-01");
    assert_eq!(caf.idk(), "100");
    assert_eq!(caf.algoritmo_firma(), "SHA1withRSA");
    assert!(caf.public_key_pem().is_some());
    assert_ne!(caf.raw_da().len(), 0);
    assert_ne!(caf.raw_xml().len(), 0);
}

#[test]
fn test_fixture_caf_33_folio_range_check() {
    let xml_path = find_fixture_path("caf-33.xml");
    let xml_bytes = std::fs::read(&xml_path).expect("read caf-33.xml");
    let caf = Caf::parse(&xml_bytes).expect("parse CAF");

    // Containment checks
    assert!(caf.contiene(1));
    assert!(caf.contiene(50));
    assert!(caf.contiene(100));
    assert!(!caf.contiene(0));
    assert!(!caf.contiene(101));
    assert!(!caf.contiene(9999));

    // Result verification checks
    assert!(caf.verificar_folio(1).is_ok());
    assert!(caf.verificar_folio(50).is_ok());
    assert!(caf.verificar_folio(100).is_ok());

    let err_under = caf.verificar_folio(0).unwrap_err();
    assert_eq!(
        err_under,
        Error::FolioOutOfRange {
            folio: 0,
            min: 1,
            max: 100,
        }
    );

    let err_over = caf.verificar_folio(101).unwrap_err();
    assert_eq!(
        err_over,
        Error::FolioOutOfRange {
            folio: 101,
            min: 1,
            max: 100,
        }
    );
}

#[test]
fn test_fixture_caf_33_signature_verification() {
    let xml_path = find_fixture_path("caf-33.xml");
    let pub_path = find_fixture_path("sii-test-pubkey.pub");

    let xml_bytes = std::fs::read(&xml_path).expect("read caf-33.xml");
    let pub_pem = std::fs::read_to_string(&pub_path).expect("read pubkey");
    let sii_pub = RsaPublicKey::from_pkcs1_pem(pub_pem.trim()).expect("parse sii pubkey");

    let mut caf = Caf::parse(&xml_bytes).expect("parse CAF");
    assert!(!caf.is_firma_verificada());

    caf.verificar_firma(&sii_pub).expect("verify signature");
    assert!(caf.is_firma_verificada());

    // Also test parse_and_verify convenience constructor
    let verified_caf = Caf::parse_and_verify(&xml_bytes, &sii_pub).expect("parse and verify");
    assert!(verified_caf.is_firma_verificada());
}

#[test]
fn test_fixture_caf_33_tampered_fails() {
    let xml_path = find_fixture_path("caf-33.xml");
    let pub_path = find_fixture_path("sii-test-pubkey.pub");

    let xml_bytes = std::fs::read(&xml_path).expect("read caf-33.xml");
    let pub_pem = std::fs::read_to_string(&pub_path).expect("read pubkey");
    let sii_pub = RsaPublicKey::from_pkcs1_pem(pub_pem.trim()).expect("parse sii pubkey");

    // Tamper DA range
    let xml_str = String::from_utf8(xml_bytes).expect("utf8");
    let tampered_xml = xml_str.replace("<H>100</H>", "<H>500</H>");
    let mut caf = Caf::parse(tampered_xml.as_bytes()).expect("parse without verification");
    let result = caf.verificar_firma(&sii_pub);
    assert!(result.is_err());
    assert!(!caf.is_firma_verificada());

    // Tamper FRMA signature
    let tampered_sig = xml_str
        .replace("<FRMA", "<FRMA_OLD")
        .replace("</FRMA>", "</FRMA_OLD>");
    let tampered_sig = format!("{tampered_sig}<FRMA algoritmo=\"SHA1withRSA\">AAAA</FRMA>");
    let mut caf2 = Caf::parse(tampered_sig.as_bytes()).expect("parse without verification");
    assert!(caf2.verificar_firma(&sii_pub).is_err());
}

#[test]
fn test_fixture_caf_33_ted_signing() {
    let xml_path = find_fixture_path("caf-33.xml");
    let xml_bytes = std::fs::read(&xml_path).expect("read caf-33.xml");
    let caf = Caf::parse(&xml_bytes).expect("parse CAF");

    let dd_test =
        b"<DD><RE>76086428-5</RE><TD>33</TD><F>1</F><FE>2026-01-01</FE><MNT>10000</MNT></DD>";
    let sig_bytes = caf.sign_ted(dd_test).expect("sign TED");
    assert_ne!(sig_bytes.len(), 0);

    // Signer trait produces identical signature
    let signer_sig = caf.signer().sign(dd_test).expect("signer trait");
    assert_eq!(sig_bytes, signer_sig);

    // Verify signature using the public key from the CAF
    let verifying_key = VerifyingKey::<Sha1>::new(caf.public_key().clone());
    let sig = rsa::pkcs1v15::Signature::try_from(sig_bytes.as_slice()).expect("parse signature");
    verifying_key
        .verify(dd_test, &sig)
        .expect("verify signature");
}

#[test]
fn test_fixture_caf_33_debug_redaction() {
    let xml_path = find_fixture_path("caf-33.xml");
    let xml_bytes = std::fs::read(&xml_path).expect("read caf-33.xml");
    let caf = Caf::parse(&xml_bytes).expect("parse CAF");

    let debug_str = format!("{caf:?}");
    assert!(debug_str.contains("private_key: \"<redacted>\""));
    assert!(!debug_str.contains("BEGIN RSA PRIVATE KEY"));
    assert!(!debug_str.contains("MIICXQIBAAKBgQ"));
}

// --- TASK-TEST-03: CAF folio range, signature algorithm, accessors and malformed input ---

type BoxResult<T> = std::result::Result<T, Box<dyn std::error::Error>>;

fn read_caf_fixture() -> BoxResult<String> {
    Ok(std::fs::read_to_string(find_fixture_path("caf-33.xml"))?)
}

fn read_sii_test_pubkey() -> BoxResult<RsaPublicKey> {
    let pub_pem = std::fs::read_to_string(find_fixture_path("sii-test-pubkey.pub"))?;
    Ok(RsaPublicKey::from_pkcs1_pem(pub_pem.trim())?)
}

fn between<'a>(text: &'a str, open: &str, close: &str) -> Option<&'a str> {
    let start = text.find(open)?.checked_add(open.len())?;
    let end = text.get(start..)?.find(close)?.checked_add(start)?;
    text.get(start..end)
}

#[test]
fn test_caf_single_folio_range_is_accepted() {
    let xml = read_caf_fixture()
        .expect("fixture")
        .replace("<D>1</D><H>100</H>", "<D>7</D><H>7</H>");
    let caf = Caf::parse(xml.as_bytes()).expect("a one-folio CAF (D == H) is valid");
    assert_eq!(caf.rango(), (7, 7));
    assert!(caf.contiene(7));
    assert!(!caf.contiene(6));
    assert!(!caf.contiene(8));

    let reversed = read_caf_fixture()
        .expect("fixture")
        .replace("<D>1</D><H>100</H>", "<D>8</D><H>7</H>");
    assert!(matches!(
        Caf::parse(reversed.as_bytes()),
        Err(Error::InvalidCaf(_))
    ));
    let zero = read_caf_fixture()
        .expect("fixture")
        .replace("<D>1</D><H>100</H>", "<D>0</D><H>7</H>");
    assert!(matches!(
        Caf::parse(zero.as_bytes()),
        Err(Error::InvalidCaf(_))
    ));
}

#[test]
fn test_caf_unsupported_signature_algorithm_is_rejected() {
    // Same DA and FRMA bytes (a valid signature) but a different declared algorithm.
    let xml = read_caf_fixture()
        .expect("fixture")
        .replace("algoritmo=\"SHA1withRSA\"", "algoritmo=\"SHA256withRSA\"");
    let mut caf = Caf::parse(xml.as_bytes()).expect("parse");
    assert_eq!(caf.algoritmo_firma(), "SHA256withRSA");
    let err = caf
        .verificar_firma(&read_sii_test_pubkey().expect("pubkey"))
        .expect_err("only SHA1withRSA is supported");
    assert!(matches!(err, Error::CafSignature(_)), "{err:?}");
    assert!(!caf.is_firma_verificada());

    // The algorithm name is case-insensitive.
    let xml = read_caf_fixture()
        .expect("fixture")
        .replace("algoritmo=\"SHA1withRSA\"", "algoritmo=\"sha1withrsa\"");
    let mut caf = Caf::parse(xml.as_bytes()).expect("parse");
    caf.verificar_firma(&read_sii_test_pubkey().expect("pubkey"))
        .expect("SHA1withRSA in any case verifies");
}

#[test]
fn test_caf_frma_without_algorithm_defaults_to_sha1_with_rsa() {
    let xml = read_caf_fixture()
        .expect("fixture")
        .replace("<FRMA algoritmo=\"SHA1withRSA\">", "<FRMA>");
    let mut caf = Caf::parse(xml.as_bytes()).expect("parse");
    assert_eq!(caf.algoritmo_firma(), "SHA1withRSA");
    caf.verificar_firma(&read_sii_test_pubkey().expect("pubkey"))
        .expect("verifies");
    assert!(caf.is_firma_verificada());
}

#[test]
fn test_caf_key_accessors_match_fixture() {
    let xml = read_caf_fixture().expect("fixture");
    let caf = Caf::parse(xml.as_bytes()).expect("parse");
    assert_eq!(caf.rsapk_m(), between(&xml, "<M>", "</M>").expect("M"));
    assert_eq!(caf.rsapk_e(), "AQAB");

    let pem = caf.public_key_pem().expect("RSAPUBK present");
    assert_eq!(
        pem,
        between(&xml, "<RSAPUBK>", "</RSAPUBK>")
            .expect("RSAPUBK")
            .trim()
    );
    let from_pem = RsaPublicKey::from_pkcs1_pem(pem).expect("RSAPUBK is a PKCS#1 PEM key");
    assert_eq!(&from_pem, caf.public_key());

    let da_start = xml.find("<DA>").expect("DA");
    let da_end = xml.find("</DA>").expect("/DA") + "</DA>".len();
    assert_eq!(
        caf.raw_da(),
        xml.get(da_start..da_end).expect("DA slice").as_bytes()
    );
}

#[test]
fn test_caf_text_fields_cdata_and_stray_text() {
    let xml = read_caf_fixture().expect("fixture").replace(
        "<RS>EMPRESA DE PRUEBA SPA</RS>",
        "<RS><![CDATA[EMPRESA & PRUEBA SPA]]></RS>",
    );
    let caf = Caf::parse(xml.as_bytes()).expect("CDATA text is read");
    assert_eq!(caf.razon_social(), "EMPRESA & PRUEBA SPA");

    // Text after a closing tag belongs to the parent element, not to the closed field.
    let xml = read_caf_fixture()
        .expect("fixture")
        .replace("</RS><TD>", "</RS>X<TD>");
    let caf = Caf::parse(xml.as_bytes()).expect("parse");
    assert_eq!(caf.razon_social(), "EMPRESA DE PRUEBA SPA");
}

#[test]
fn test_caf_malformed_or_truncated_is_error() {
    let mismatched = read_caf_fixture()
        .expect("fixture")
        .replace("</RS>", "</RX>");
    assert!(matches!(
        Caf::parse(mismatched.as_bytes()),
        Err(Error::Xml(_))
    ));

    let xml = read_caf_fixture().expect("fixture");
    let cut = xml.find("</DA>").expect("DA");
    let truncated = xml.get(..cut).expect("prefix");
    assert!(Caf::parse(truncated.as_bytes()).is_err());
    assert!(Caf::parse(b"").is_err());
}
