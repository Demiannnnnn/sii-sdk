//! Test envelopes from "another taxpayer", to exercise the interchange flow (INTER-01, RF-06).
//!
//! The certification of an issuer includes a stage where the SII sends envelopes and the taxpayer
//! answers them, some with errors on purpose. This module builds that kind of file locally: every
//! company and document is invented.

use sii::codes::TipoDte;
use sii::dte::{Detalle, Dte, Emisor, Receptor, format_date, parse_date};
use sii::signature::{Certificate, SignatureOptions, Signer, sign_dte};
use sii::types::{Clock, Monto, Rut};
use sii::{EnvioDte, Result, codificar_iso_8859_1};

/// Issuer of every test envelope.
const RUT_EMISOR: &str = "76.086.428-5";
/// Receiver used when the envelope or a document is addressed to somebody else.
const RUT_AJENO: &str = "12.345.678-5";

/// What is wrong with a test envelope.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EscenarioIntercambio {
    /// Nothing: two valid invoices for the receiver.
    Conforme,
    /// The cover changed after signing.
    FirmaEnvioInvalida,
    /// The envelope is addressed to another taxpayer.
    OtroReceptor,
    /// The second invoice changed after signing; the envelope signature is valid.
    FirmaDteInvalida,
    /// The second invoice is addressed to another taxpayer.
    DteOtroReceptor,
    /// The second invoice is the first one again.
    DteRepetido,
}

/// Builds the file another taxpayer would send to `receptor`, encoded in ISO-8859-1.
///
/// `signer` and `cert` belong to the invented issuer: use a test key, never a real certificate.
///
/// # Errors
///
/// Returns [`sii::Error`] if a document cannot be built or signed.
pub fn envio_de_otro_contribuyente(
    escenario: EscenarioIntercambio,
    receptor: Rut,
    clock: &dyn Clock,
    signer: &dyn Signer,
    cert: &dyn Certificate,
) -> Result<Vec<u8>> {
    use EscenarioIntercambio as E;

    let ajeno = Rut::parse(RUT_AJENO)?;
    let fecha = format_date(&clock.now().date());
    let primera = sign_dte(&factura(101, receptor, &fecha)?.to_xml()?, signer, cert)?;
    let segunda = match escenario {
        E::DteRepetido => primera.clone(),
        E::DteOtroReceptor => sign_dte(&factura(102, ajeno, &fecha)?.to_xml()?, signer, cert)?,
        E::Conforme | E::FirmaEnvioInvalida | E::OtroReceptor | E::FirmaDteInvalida => {
            sign_dte(&factura(102, receptor, &fecha)?.to_xml()?, signer, cert)?
        }
    };
    let segunda = if escenario == E::FirmaDteInvalida {
        alter(&segunda, "Asesoría", "Asesoria")
    } else {
        segunda
    };

    let destinatario = if escenario == E::OtroReceptor {
        ajeno
    } else {
        receptor
    };
    let emisor = Rut::parse(RUT_EMISOR)?;
    let mut envio =
        EnvioDte::nuevo(emisor, emisor, parse_date("2026-01-15")?, 0).con_receptor(destinatario);
    envio.agregar(TipoDte::FacturaAfecta, &primera)?;
    envio.agregar(TipoDte::FacturaAfecta, &segunda)?;
    let xml_out = envio.firmar(clock, signer, cert, SignatureOptions::default())?;
    let payload = if escenario == E::FirmaEnvioInvalida {
        alter(&xml_out, "<NroResol>0</NroResol>", "<NroResol>1</NroResol>")
    } else {
        xml_out
    };
    Ok(codificar_iso_8859_1(&payload))
}

fn factura(folio: u64, receptor: Rut, fecha: &str) -> Result<Dte> {
    Dte::factura_afecta()
        .folio(folio)
        .fch_emis_str(fecha)?
        .emisor(
            Emisor::new(
                Rut::parse(RUT_EMISOR)?,
                "PROVEEDOR ÑUÑOA DE PRUEBA SPA",
                "SERVICIOS INFORMATICOS",
                620_100,
                "CALLE FALSA 123",
                "ÑUÑOA",
            )
            .ciudad_origen("SANTIAGO"),
        )
        .receptor(Receptor::new(
            receptor,
            "CLIENTE DE PRUEBAS SA",
            "SERVICIOS",
            "AVENIDA CENTRAL 456",
            "PROVIDENCIA",
        ))
        .item(
            Detalle::new(1, "Asesoría de prueba", Monto::from_pesos(100_000))
                .qty(1)
                .prc(Monto::from_pesos(100_000)),
        )
        .build()
}

fn alter(xml: &[u8], from: &str, to: &str) -> Vec<u8> {
    String::from_utf8_lossy(xml).replace(from, to).into_bytes()
}
