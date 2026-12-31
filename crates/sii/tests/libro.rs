//! Integration tests for purchase and sales ledger (TASK-LIBRO-01).

use quick_xml::events::Event;
use quick_xml::reader::Reader;
use quick_xml::writer::Writer;
use rsa::RsaPrivateKey;
use rsa::RsaPublicKey;
use rsa::pkcs1v15::SigningKey;
use rsa::rand_core::OsRng;
use rsa::signature::{SignatureEncoding, Signer as _};
use sha1::Sha1;
use sii::codes::TipoDte;
use sii::dte::{Detalle, Dte, Emisor, Receptor};
use sii::libro::{
    CodIvaNoRec, DetalleLibro, FactorProporcionalidad, LibroCompraVenta, OtroImpuesto,
    PeriodoTributario, TipoDocLibro, TipoLibro, TipoOperacion, TotalesPeriodo,
};
use sii::signature::{SignatureOptions, Signer, X509Certificate, verify, verify_by_reference};
use sii::types::{ManualClock, Monto, Rut};
use std::io::Cursor;

type TestResult = std::result::Result<(), Box<dyn std::error::Error>>;

struct TestSigner {
    private_key: RsaPrivateKey,
}

impl Signer for TestSigner {
    fn sign(&self, data: &[u8]) -> sii::Result<Vec<u8>> {
        let key = SigningKey::<Sha1>::new(self.private_key.clone());
        Ok(key.sign(data).to_vec())
    }
}

fn test_signer_and_cert() -> Result<(TestSigner, X509Certificate), Box<dyn std::error::Error>> {
    let mut rng = OsRng;
    let priv_key = RsaPrivateKey::new(&mut rng, 2048)?;
    let pub_key = RsaPublicKey::from(&priv_key);
    let cert = X509Certificate::from_parts(vec![0x30, 0x03, 0x02, 0x01, 0x01], pub_key);
    Ok((
        TestSigner {
            private_key: priv_key,
        },
        cert,
    ))
}

fn clock() -> Result<ManualClock, Box<dyn std::error::Error>> {
    let date = time::Date::from_calendar_date(2026, time::Month::October, 21)?;
    let t = time::Time::from_hms(12, 30, 0)?;
    Ok(ManualClock::new(date.with_time(t).assume_utc()))
}

fn resol_date() -> Result<time::Date, Box<dyn std::error::Error>> {
    Ok(time::Date::from_calendar_date(
        2014,
        time::Month::August,
        22,
    )?)
}

/// Strips comments and non-significant whitespace from XML bytes to yield canonical XML.
fn canonicalize_xml(bytes: &[u8]) -> Result<Vec<u8>, quick_xml::Error> {
    let mut reader = Reader::from_reader(bytes);
    reader.config_mut().trim_text(true);
    let mut writer = Writer::new(Cursor::new(Vec::new()));

    let mut buf = Vec::new();
    loop {
        match reader.read_event_into(&mut buf)? {
            Event::Eof => break,
            Event::Comment(_) | Event::Decl(_) => {}
            event => {
                writer.write_event(event)?;
            }
        }
        buf.clear();
    }

    Ok(writer.into_inner().into_inner())
}

#[test]
fn test_serialize_libro_against_fixture() -> TestResult {
    let fixture_raw = include_bytes!("fixtures/libro-venta.xml");
    let expected_canonical = canonicalize_xml(fixture_raw)?;

    let rut_emisor = Rut::parse("76.086.428-5")?;
    let rut_envia = Rut::parse("11.111.111-1")?;
    let periodo = PeriodoTributario::new(2026, 10)?;
    let rut_cliente = Rut::parse("77.777.777-7")?;

    let mut libro = LibroCompraVenta::nuevo(
        rut_emisor,
        rut_envia,
        periodo,
        resol_date()?,
        0,
        TipoOperacion::Venta,
    );

    let doc1 = DetalleLibro::new(TipoDte::FacturaAfecta, 101)
        .fch_doc_str("2026-10-15")?
        .rut_doc(rut_cliente)
        .rzn_soc("CLIENTE DE PRUEBAS SA")
        .mnt_exe(Monto::ZERO)
        .mnt_neto(Monto::from_pesos(100_000))
        .mnt_iva(Monto::from_pesos(19_000))
        .mnt_total(Monto::from_pesos(119_000));

    let doc2 = DetalleLibro::new(TipoDte::FacturaAfecta, 102)
        .fch_doc_str("2026-10-20")?
        .rut_doc(rut_cliente)
        .rzn_soc("CLIENTE DE PRUEBAS SA")
        .mnt_exe(Monto::ZERO)
        .mnt_neto(Monto::from_pesos(50_000))
        .mnt_iva(Monto::from_pesos(9_500))
        .mnt_total(Monto::from_pesos(59_500));

    libro.agregar_detalle(doc1);
    libro.agregar_detalle(doc2);

    let generated_xml = libro.to_xml(&clock()?)?;
    let generated_canonical = canonicalize_xml(&generated_xml)?;

    assert_eq!(
        String::from_utf8(generated_canonical.clone())?,
        String::from_utf8(expected_canonical.clone())?,
        "generated LibroCompraVenta canonical XML must match fixture byte-for-byte"
    );
    assert_eq!(generated_canonical, expected_canonical);

    Ok(())
}

#[test]
fn test_totales_periodo_auto_aggregation() -> TestResult {
    let rut_emisor = Rut::parse("76.086.428-5")?;
    let rut_envia = Rut::parse("11.111.111-1")?;
    let periodo = PeriodoTributario::new(2026, 10)?;
    let rut_cliente = Rut::parse("77.777.777-7")?;

    let mut libro = LibroCompraVenta::nuevo(
        rut_emisor,
        rut_envia,
        periodo,
        resol_date()?,
        0,
        TipoOperacion::Venta,
    );

    // 2 active Facturas Afectas (33)
    libro.agregar_detalle(
        DetalleLibro::new(TipoDte::FacturaAfecta, 1)
            .rut_doc(rut_cliente)
            .mnt_neto(Monto::from_pesos(100_000))
            .mnt_iva(Monto::from_pesos(19_000)),
    );
    libro.agregar_detalle(
        DetalleLibro::new(TipoDte::FacturaAfecta, 2)
            .rut_doc(rut_cliente)
            .mnt_neto(Monto::from_pesos(200_000))
            .mnt_iva(Monto::from_pesos(38_000)),
    );

    // 1 annulled Factura Afecta (33) - should not contribute amounts to totals
    libro.agregar_detalle(DetalleLibro::new(TipoDte::FacturaAfecta, 3).anulado(true));

    // 1 Factura Exenta (34)
    libro.agregar_detalle(
        DetalleLibro::new(TipoDte::FacturaExenta, 1)
            .rut_doc(rut_cliente)
            .mnt_exe(Monto::from_pesos(50_000)),
    );

    // 1 Nota de Credito (61)
    libro.agregar_detalle(
        DetalleLibro::new(TipoDte::NotaCredito, 1)
            .rut_doc(rut_cliente)
            .mnt_neto(Monto::from_pesos(30_000))
            .mnt_iva(Monto::from_pesos(5_700)),
    );

    let totales = libro.calcular_totales()?;
    assert_eq!(totales.len(), 3, "expected totals for 33, 34 and 61");

    // Totales for Factura Afecta (33)
    let tot33 = totales
        .iter()
        .find(|t| t.tpo_doc == TipoDte::FacturaAfecta)
        .ok_or("missing 33")?;
    assert_eq!(tot33.tot_doc, 3);
    assert_eq!(tot33.tot_anulado, Some(1));
    assert_eq!(tot33.tot_mnt_neto, Monto::from_pesos(300_000));
    assert_eq!(tot33.tot_mnt_iva, Monto::from_pesos(57_000));
    assert_eq!(tot33.tot_mnt_total, Monto::from_pesos(357_000));

    // Totales for Factura Exenta (34)
    let tot34 = totales
        .iter()
        .find(|t| t.tpo_doc == TipoDte::FacturaExenta)
        .ok_or("missing 34")?;
    assert_eq!(tot34.tot_doc, 1);
    assert_eq!(tot34.tot_anulado, None);
    assert_eq!(tot34.tot_mnt_exe, Monto::from_pesos(50_000));
    assert_eq!(tot34.tot_mnt_total, Monto::from_pesos(50_000));

    // Totales for Nota de Credito (61)
    let tot61 = totales
        .iter()
        .find(|t| t.tpo_doc == TipoDte::NotaCredito)
        .ok_or("missing 61")?;
    assert_eq!(tot61.tot_doc, 1);
    assert_eq!(tot61.tot_mnt_neto, Monto::from_pesos(30_000));
    assert_eq!(tot61.tot_mnt_iva, Monto::from_pesos(5_700));
    assert_eq!(tot61.tot_mnt_total, Monto::from_pesos(35_700));

    Ok(())
}

#[test]
fn test_libro_signed_verifies() -> TestResult {
    let (signer, cert) = test_signer_and_cert()?;

    let rut_emisor = Rut::parse("76.086.428-5")?;
    let rut_envia = Rut::parse("11.111.111-1")?;
    let periodo = PeriodoTributario::new(2026, 10)?;
    let rut_cliente = Rut::parse("77.777.777-7")?;

    let mut libro = LibroCompraVenta::nuevo(
        rut_emisor,
        rut_envia,
        periodo,
        resol_date()?,
        0,
        TipoOperacion::Venta,
    );

    libro.agregar_detalle(
        DetalleLibro::new(TipoDte::FacturaAfecta, 101)
            .fch_doc_str("2026-10-15")?
            .rut_doc(rut_cliente)
            .rzn_soc("CLIENTE DE PRUEBAS SA")
            .mnt_neto(Monto::from_pesos(100_000))
            .mnt_iva(Monto::from_pesos(19_000)),
    );

    let signed_xml = libro.firmar(&clock()?, &signer, &cert, SignatureOptions::default())?;

    // Verify by reference to the EnvioLibro ID
    assert!(
        verify_by_reference(&signed_xml, libro.envio_id_str())?,
        "signature over EnvioLibro must verify by reference"
    );

    // Verify using standard enveloped verify
    assert!(
        verify(&signed_xml)?,
        "signature over EnvioLibro must verify with standard verify"
    );

    let xml_text = String::from_utf8(signed_xml)?;
    assert!(xml_text.starts_with("<?xml version=\"1.0\" encoding=\"ISO-8859-1\"?>"));
    assert!(xml_text.contains("<TipoOperacion>VENTA</TipoOperacion>"));
    assert!(xml_text.contains("<PeriodoTributario>2026-10</PeriodoTributario>"));
    assert!(xml_text.contains("<TmstFirma>2026-10-21T12:30:00</TmstFirma>"));
    assert!(xml_text.trim_end().ends_with("</LibroCompraVenta>"));

    Ok(())
}

#[test]
fn test_libro_signature_tamper_is_detected() -> TestResult {
    let (signer, cert) = test_signer_and_cert()?;

    let rut_emisor = Rut::parse("76.086.428-5")?;
    let rut_envia = Rut::parse("11.111.111-1")?;
    let periodo = PeriodoTributario::new(2026, 10)?;
    let rut_cliente = Rut::parse("77.777.777-7")?;

    let mut libro = LibroCompraVenta::nuevo(
        rut_emisor,
        rut_envia,
        periodo,
        resol_date()?,
        0,
        TipoOperacion::Venta,
    );

    libro.agregar_detalle(
        DetalleLibro::new(TipoDte::FacturaAfecta, 101)
            .rut_doc(rut_cliente)
            .mnt_neto(Monto::from_pesos(100_000))
            .mnt_iva(Monto::from_pesos(19_000)),
    );

    let signed_xml = libro.firmar(&clock()?, &signer, &cert, SignatureOptions::default())?;
    assert!(verify(&signed_xml)?);

    // Tamper with payload (change net amount)
    let text = String::from_utf8(signed_xml)?;
    let tampered = text.replace("<MntNeto>100000</MntNeto>", "<MntNeto>999999</MntNeto>");

    assert!(
        !verify(tampered.as_bytes())?,
        "tampered XML payload must fail signature verification"
    );
    assert!(
        !verify_by_reference(tampered.as_bytes(), libro.envio_id_str())?,
        "tampered XML payload must fail verify_by_reference"
    );

    Ok(())
}

#[test]
fn test_agregar_dte_and_dte_timbrado() -> TestResult {
    let rut_emisor = Rut::parse("76.086.428-5")?;
    let rut_receptor = Rut::parse("77.777.777-7")?;

    let emisor = Emisor::new(
        rut_emisor,
        "DISTRIBUIDORA Y COMERCIAL EJEMPLO SPA",
        "VENTA AL POR MAYOR",
        465_900,
        "AVENIDA LIBERTADOR 1234",
        "SANTIAGO",
    );
    let receptor = Receptor::new(
        rut_receptor,
        "CLIENTE DE PRUEBAS SA",
        "SERVICIOS INFORMATICOS",
        "CALLE COMERCIAL 567",
        "PROVIDENCIA",
    );

    let dte = Dte::factura_afecta()
        .folio(501)
        .fch_emis_str("2026-10-18")?
        .emisor(emisor)
        .receptor(receptor)
        .item(
            Detalle::new(1, "Licencia de software", Monto::from_pesos(100_000))
                .qty(1)
                .prc(Monto::from_pesos(100_000)),
        )
        .build()?;

    // In a sales ledger, the counterparty is the receptor
    let mut libro_venta = LibroCompraVenta::nuevo(
        rut_emisor,
        Rut::parse("11.111.111-1")?,
        PeriodoTributario::new(2026, 10)?,
        resol_date()?,
        0,
        TipoOperacion::Venta,
    );
    libro_venta.agregar_dte(&dte);
    assert_eq!(libro_venta.len(), 1);
    let doc_venta = &libro_venta.detalles()[0];
    assert_eq!(doc_venta.tipo_doc, TipoDte::FacturaAfecta);
    assert_eq!(doc_venta.nro_doc, 501);
    assert_eq!(doc_venta.rut_doc, Some(rut_receptor));
    assert_eq!(doc_venta.rzn_soc.as_deref(), Some("CLIENTE DE PRUEBAS SA"));
    assert_eq!(doc_venta.mnt_neto, Some(Monto::from_pesos(100_000)));
    assert_eq!(doc_venta.mnt_iva, Some(Monto::from_pesos(19_000)));
    assert_eq!(doc_venta.mnt_total, Some(Monto::from_pesos(119_000)));

    // In a purchase ledger, the counterparty is the emisor
    let mut libro_compra = LibroCompraVenta::nuevo(
        rut_receptor,
        Rut::parse("11.111.111-1")?,
        PeriodoTributario::new(2026, 10)?,
        resol_date()?,
        0,
        TipoOperacion::Compra,
    );
    libro_compra.agregar_dte(&dte);
    let doc_compra = &libro_compra.detalles()[0];
    assert_eq!(doc_compra.rut_doc, Some(rut_emisor));
    assert_eq!(
        doc_compra.rzn_soc.as_deref(),
        Some("DISTRIBUIDORA Y COMERCIAL EJEMPLO SPA")
    );

    Ok(())
}

#[test]
fn test_libro_manual_totales() -> TestResult {
    let (signer, cert) = test_signer_and_cert()?;

    let rut_emisor = Rut::parse("76.086.428-5")?;
    let mut libro = LibroCompraVenta::nuevo(
        rut_emisor,
        Rut::parse("11.111.111-1")?,
        PeriodoTributario::new(2026, 10)?,
        resol_date()?,
        0,
        TipoOperacion::Venta,
    );

    libro.agregar_totales(
        TotalesPeriodo::new(TipoDte::FacturaAfecta, 10)
            .tot_mnt_neto(Monto::from_pesos(1_000_000))
            .tot_mnt_iva(Monto::from_pesos(190_000))
            .tot_mnt_total(Monto::from_pesos(1_190_000)),
    );

    assert_eq!(libro.len(), 0);
    assert!(libro.is_empty());

    let signed_xml = libro.firmar(&clock()?, &signer, &cert, SignatureOptions::default())?;
    assert!(verify(&signed_xml)?);

    let text = String::from_utf8(signed_xml)?;
    assert!(text.contains("<TotDoc>10</TotDoc>"));
    assert!(text.contains("<TotMntNeto>1000000</TotMntNeto>"));
    assert!(!text.contains("<Detalle>"));

    Ok(())
}

#[test]
fn test_libro_empty_sin_movimiento() -> TestResult {
    let rut_emisor = Rut::parse("76.086.428-5")?;
    let libro = LibroCompraVenta::nuevo(
        rut_emisor,
        Rut::parse("11.111.111-1")?,
        PeriodoTributario::new(2026, 10)?,
        resol_date()?,
        0,
        TipoOperacion::Venta,
    );

    let xml = libro.to_xml(&clock()?)?;
    let text = String::from_utf8(xml)?;
    assert!(text.contains("<Caratula>"));
    assert!(text.contains("<TmstFirma>2026-10-21T12:30:00</TmstFirma>"));
    assert!(!text.contains("<ResumenPeriodo>"));
    assert!(!text.contains("<Detalle>"));

    Ok(())
}

#[test]
fn test_periodo_tributario_validation() {
    assert!(PeriodoTributario::new(2026, 1).is_ok());
    assert!(PeriodoTributario::new(2026, 12).is_ok());
    assert!(PeriodoTributario::new(1999, 5).is_err());
    assert!(PeriodoTributario::new(2100, 5).is_err());
    assert!(PeriodoTributario::new(2026, 0).is_err());
    assert!(PeriodoTributario::new(2026, 13).is_err());

    let p = PeriodoTributario::parse("2026-05").unwrap();
    assert_eq!(p.year(), 2026);
    assert_eq!(p.month(), 5);
    assert_eq!(p.to_string(), "2026-05");
    assert_eq!(p.to_compact_str(), "202605");

    assert!(PeriodoTributario::parse("2026/05").is_err());
    assert!(PeriodoTributario::parse("2026").is_err());
    assert!(PeriodoTributario::parse("invalid").is_err());
}

/// The seven purchases of the certification set, with invented amounts (LIBRO-02).
fn libro_de_compras_del_set() -> Result<LibroCompraVenta, Box<dyn std::error::Error>> {
    let papel = |code: u16, folio: u64| -> sii::Result<DetalleLibro> {
        Ok(DetalleLibro::new(TipoDocLibro::new(code)?, folio))
    };
    let pesos = Monto::from_pesos;
    let detalles = [
        // Paper invoice with full credit.
        papel(30, 234)?
            .mnt_neto(pesos(40_000))
            .mnt_iva(pesos(7_600)),
        // Electronic invoice with an exempt part.
        DetalleLibro::new(TipoDte::FacturaAfecta, 32)
            .mnt_exe(pesos(10_000))
            .mnt_neto(pesos(20_000))
            .mnt_iva(pesos(3_800)),
        // Shared-use IVA.
        papel(30, 781)?
            .mnt_neto(pesos(30_000))
            .mnt_iva(Monto::ZERO)
            .iva_uso_comun(pesos(5_700)),
        // Paper credit note.
        papel(60, 451)?.mnt_neto(pesos(2_000)).mnt_iva(pesos(380)),
        // Free delivery.
        DetalleLibro::new(TipoDte::FacturaAfecta, 67)
            .mnt_neto(pesos(12_000))
            .mnt_iva(Monto::ZERO)
            .iva_no_recuperable(CodIvaNoRec::EntregaGratuita, pesos(2_280)),
        // Purchase invoice with the IVA withheld in full.
        papel(46, 9)?
            .mnt_neto(pesos(10_000))
            .mnt_iva(pesos(1_900))
            .otro_impuesto(OtroImpuesto::iva_retenido_total(19, pesos(1_900))),
        papel(60, 211)?.mnt_neto(pesos(9_000)).mnt_iva(pesos(1_710)),
    ];
    let mut libro = LibroCompraVenta::nuevo(
        Rut::parse("76.086.428-5")?,
        Rut::parse("11.111.111-1")?,
        PeriodoTributario::new(2026, 10)?,
        resol_date()?,
        0,
        TipoOperacion::Compra,
    )
    .tipo_libro(TipoLibro::Especial)
    .folio_notificacion(2)
    .factor_proporcionalidad(FactorProporcionalidad::parse("0.60")?);
    for detalle in detalles {
        libro.agregar_detalle(
            detalle
                .tasa_imp(19)
                .fch_doc_str("2026-10-15")?
                .rut_doc(Rut::parse("77.777.777-7")?)
                .rzn_soc("PROVEEDOR DE PRUEBAS SA"),
        );
    }
    Ok(libro)
}

#[test]
fn a_purchase_ledger_separates_each_kind_of_iva() -> TestResult {
    let xml = String::from_utf8(libro_de_compras_del_set()?.to_xml(&clock()?)?)?;

    assert!(xml.contains(
        "<TipoOperacion>COMPRA</TipoOperacion><TipoLibro>ESPECIAL</TipoLibro><TipoEnvio>TOTAL</TipoEnvio><FolioNotificacion>2</FolioNotificacion>"
    ));
    // Paper invoices: 7.600 with credit and 5.700 of shared use, of which 60 % gives credit.
    assert!(xml.contains(
        "<TotalesPeriodo><TpoDoc>30</TpoDoc><TotDoc>2</TotDoc><TotMntExe>0</TotMntExe><TotMntNeto>70000</TotMntNeto><TotMntIVA>7600</TotMntIVA><TotOpIVAUsoComun>1</TotOpIVAUsoComun><TotIVAUsoComun>5700</TotIVAUsoComun><FctProp>0.6</FctProp><TotCredIVAUsoComun>3420</TotCredIVAUsoComun><TotMntTotal>83300</TotMntTotal></TotalesPeriodo>"
    ));
    assert!(xml.contains(
        "<TotMntIVA>3800</TotMntIVA><TotIVANoRec><CodIVANoRec>4</CodIVANoRec><TotOpIVANoRec>1</TotOpIVANoRec><TotMntIVANoRec>2280</TotMntIVANoRec></TotIVANoRec><TotMntTotal>48080</TotMntTotal>"
    ));
    assert!(xml.contains(
        "<TpoDoc>46</TpoDoc><TotDoc>1</TotDoc><TotMntExe>0</TotMntExe><TotMntNeto>10000</TotMntNeto><TotMntIVA>1900</TotMntIVA><TotOtrosImp><CodImp>15</CodImp><TotMntImp>1900</TotMntImp></TotOtrosImp><TotMntTotal>10000</TotMntTotal>"
    ));
    assert!(
        xml.contains("<MntIVA>0</MntIVA><IVAUsoComun>5700</IVAUsoComun><MntTotal>35700</MntTotal>")
    );
    assert!(xml.contains(
        "<MntIVA>0</MntIVA><IVANoRec><CodIVANoRec>4</CodIVANoRec><MntIVANoRec>2280</MntIVANoRec></IVANoRec><MntTotal>14280</MntTotal>"
    ));
    assert!(xml.contains(
        "<OtrosImp><CodImp>15</CodImp><TasaImp>19</TasaImp><MntImp>1900</MntImp></OtrosImp><MntTotal>10000</MntTotal>"
    ));
    Ok(())
}

#[test]
fn a_purchase_ledger_verifies_after_signing() -> TestResult {
    let (signer, cert) = test_signer_and_cert()?;
    let libro = libro_de_compras_del_set()?;
    let xml_out = libro.firmar(&clock()?, &signer, &cert, SignatureOptions::default())?;
    assert!(verify(&xml_out)?);
    Ok(())
}

#[test]
fn a_ledger_that_breaks_the_format_is_not_written() -> TestResult {
    let nuevo = || -> Result<LibroCompraVenta, Box<dyn std::error::Error>> {
        Ok(LibroCompraVenta::nuevo(
            Rut::parse("76.086.428-5")?,
            Rut::parse("11.111.111-1")?,
            PeriodoTributario::new(2026, 10)?,
            resol_date()?,
            0,
            TipoOperacion::Compra,
        ))
    };
    // ESPECIAL without notification folio.
    assert!(
        nuevo()?
            .tipo_libro(TipoLibro::Especial)
            .to_xml(&clock()?)
            .is_err()
    );

    let factura = || DetalleLibro::new(TipoDte::FacturaAfecta, 1);
    let tax = OtroImpuesto {
        codigo: 28,
        tasa: None,
        monto: Monto::from_pesos(1),
    };
    for detalle in [
        // Shared-use IVA without the factor of the period.
        factura().iva_uso_comun(Monto::from_pesos(1_900)),
        factura().rzn_soc("x".repeat(51)),
        // A tax the SDK cannot add or subtract on its own.
        factura().otro_impuesto(tax),
        // Boletas only go in the summary, and dispatch guides have their own ledger.
        DetalleLibro::new(TipoDte::Boleta, 1),
        DetalleLibro::new(TipoDte::GuiaDespacho, 1),
    ] {
        let mut libro = nuevo()?;
        libro.agregar_detalle(detalle);
        assert!(libro.to_xml(&clock()?).is_err());
    }
    let mut libro = nuevo()?;
    libro.agregar_detalle(factura().otro_impuesto(tax).mnt_total(Monto::from_pesos(1)));
    assert!(libro.to_xml(&clock()?).is_ok());

    assert!(TipoDocLibro::new(31).is_err());
    assert!(CodIvaNoRec::try_from(5).is_err());
    Ok(())
}

#[test]
fn proportionality_factor_reads_writes_and_rounds() -> TestResult {
    for (text, written) in [
        ("0.60", "0.6"),
        ("0,6", "0.6"),
        ("1", "1"),
        ("1.0000", "1"),
        ("0", "0"),
        ("0.0125", "0.0125"),
    ] {
        assert_eq!(FactorProporcionalidad::parse(text)?.to_string(), written);
    }
    for text in ["", "1.1", "2", "-0.5", "0.12345", ".5", "0.", "sesenta"] {
        assert!(FactorProporcionalidad::parse(text).is_err(), "{text}");
    }
    let factor = FactorProporcionalidad::parse("0.60")?;
    assert_eq!(
        factor.aplicar(Monto::from_pesos(22_876))?,
        Monto::from_pesos(13_726)
    );
    Ok(())
}

#[cfg(feature = "serde")]
#[test]
fn ledger_documents_survive_json() -> TestResult {
    let libro = libro_de_compras_del_set()?;
    for detalle in libro.detalles() {
        let json = serde_json::to_string(detalle)?;
        assert_eq!(&serde_json::from_str::<DetalleLibro>(&json)?, detalle);
    }
    // Files written before LIBRO-02 use the DTE name and lack the new fields.
    let old: DetalleLibro =
        serde_json::from_str(r#"{"tipo_doc":"FacturaAfecta","nro_doc":1,"anulado":false}"#)?;
    assert_eq!(old.tipo_doc, TipoDte::FacturaAfecta);
    assert_eq!(old.iva_no_rec, [] as [sii::IvaNoRecuperable; 0]);
    assert!(serde_json::from_str::<TipoDocLibro>("31").is_err());
    Ok(())
}
