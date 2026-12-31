//! Interchange between taxpayers (INTER-01): reading an `EnvioDTE` from another issuer and
//! answering it with `RespuestaDTE` (receipt and commercial result) and `EnvioRecibos` (Ley 19.983).
//!
//! Sources: SII, "Formato de información de respuesta" (`formato_ic.pdf`) and "Descripción del recibo
//! Ley 19.983" (`desc_19983.pdf`); summary in `docs/md/dte-spec.md` §10.
//!
//! Like the rest of the crate it is sans-IO: the host receives and sends the files, keeps the
//! envelopes it has already seen, and decides the commercial answer.
//!
//! # Example
//!
//! ```no_run
//! use sii::intercambio::{CaratulaRespuesta, EnvioRecibido, RespuestaDte};
//! use sii::signature::{Certificate, SignatureOptions, Signer};
//! use sii::types::{Clock, Rut};
//!
//! # fn example(xml: &[u8], clock: &dyn Clock, signer: &dyn Signer, cert: &dyn Certificate)
//! # -> Result<(), Box<dyn std::error::Error>> {
//! let us = Rut::parse("77.777.777-7")?;
//! let envio = EnvioRecibido::parse(xml)?;
//! let recepcion = envio.recepcion(us, "envio-123.xml", 1, clock);
//! let answer = RespuestaDte::recepcion_envio(
//!     CaratulaRespuesta::nueva(us, *envio.rut_emisor(), 1),
//!     recepcion,
//! )
//! .firmar(clock, signer, cert, SignatureOptions::default())?;
//! # let _ = answer;
//! # Ok(())
//! # }
//! ```

use crate::codes::TipoDte;
use crate::dte::{format_date, parse_date};
use crate::error::Error;
use crate::signature::{
    Certificate, SignatureOptions, Signer, reference_uri, sign_targeting_before, verify_pair,
};
use crate::ted::Ted;
use crate::types::{Clock, Monto, Rut, format_timestamp};
use crate::xml_doc::{Document, Element, Located, encode_iso_8859_1};
use quick_xml::escape::escape;
use std::fmt::Write as _;

const ROOT_ATTRIBUTES: &str = "xmlns=\"http://www.sii.cl/SiiDte\" xmlns:xsi=\"http://www.w3.org/2001/XMLSchema-instance\" xsi:schemaLocation=\"http://www.sii.cl/SiiDte";
const XML_DECLARATION: &str = "<?xml version=\"1.0\" encoding=\"ISO-8859-1\"?>";
const RESULTADO_ID: &str = "ResultadoEnvio";
const SET_RECIBOS_ID: &str = "SetDteRecibidos";

/// Fixed legal text of every receipt of goods or services (Ley 19.983).
pub const DECLARACION_RECIBO: &str = "El acuse de recibo que se declara en este acto, de acuerdo a lo dispuesto en la letra b) del Art. 4, y la letra c) del Art. 5 de la Ley 19.983, acredita que la entrega de mercaderias o servicio(s) prestado(s) ha(n) sido recibido(s).";

/// Largest number of answers or receipts in one document.
const MAX_DETALLES: usize = 1000;
/// Document types a receipt of the Ley 19.983 accepts.
const TIPOS_CON_RECIBO: [u16; 5] = [33, 34, 43, 46, 52];

// ---------------------------------------------------------------------------------------------
// Reading
// ---------------------------------------------------------------------------------------------

/// Result of checking a signature of a received document (SIG-02).
///
/// It says whether the content is the one that was signed. Whether the certificate is current, not
/// revoked, and authorized for the issuer is for the host to check with the SII.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum EstadoFirma {
    /// The signature matches the content.
    Valida,
    /// The signature does not match, covers something else, or is malformed.
    Invalida,
    /// There is no signature.
    Ausente,
}

/// `EnvioDTE` received from another issuer (RF-01).
///
/// Reading does not require valid signatures: they are domain values, so the host can answer the
/// envelope with the right code.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EnvioRecibido {
    id: String,
    rut_emisor: Rut,
    rut_envia: Rut,
    rut_receptor: Rut,
    fch_resol: time::Date,
    nro_resol: u32,
    tmst_firma: String,
    digest: Option<String>,
    firma: EstadoFirma,
    documentos: Vec<DteRecibido>,
}

/// One DTE inside an [`EnvioRecibido`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DteRecibido {
    documento: DocumentoRef,
    razon_social_emisor: String,
    firma: EstadoFirma,
    ted: Option<String>,
    xml: String,
}

/// Data that identifies a document in every answer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DocumentoRef {
    /// SII code of the type. Another issuer may send types this crate does not build.
    pub tipo: u16,
    /// Folio.
    pub folio: u64,
    /// Issue date.
    pub fch_emis: time::Date,
    /// Issuer RUT written in the document.
    pub rut_emisor: Rut,
    /// Receiver RUT written in the document.
    pub rut_receptor: Rut,
    /// Total amount.
    pub monto_total: Monto,
}

impl DocumentoRef {
    /// Returns the type when this crate knows it.
    #[must_use]
    pub fn tipo_dte(&self) -> Option<TipoDte> {
        TipoDte::try_from(self.tipo).ok()
    }
}

impl DteRecibido {
    /// Returns type, folio, date, parties, and total.
    #[must_use]
    pub const fn documento(&self) -> &DocumentoRef {
        &self.documento
    }

    /// Returns the name of the issuer as written in the document.
    #[must_use]
    pub fn razon_social_emisor(&self) -> &str {
        &self.razon_social_emisor
    }

    /// Returns the state of the signature over this document.
    #[must_use]
    pub const fn firma(&self) -> EstadoFirma {
        self.firma
    }

    /// Returns the `<DTE>` as it came, to keep it as the original.
    #[must_use]
    pub fn xml(&self) -> &str {
        &self.xml
    }

    /// Reads the electronic stamp of the document.
    ///
    /// # Errors
    ///
    /// Returns [`Error`] if the document has no `<TED>` or it is malformed.
    pub fn ted(&self) -> Result<Ted, Error> {
        let xml = self
            .ted
            .as_deref()
            .ok_or_else(|| Error::Xml("document has no <TED>".into()))?;
        Ted::parse(&encode_iso_8859_1(xml))
    }

    /// Returns the receipt code of this document for an envelope addressed to `receptor`.
    #[must_use]
    pub fn evaluar(&self, rut_emisor_envio: Rut, receptor: Rut) -> CodigoRecepcionDte {
        if self.firma != EstadoFirma::Valida {
            CodigoRecepcionDte::ErrorFirma
        } else if self.documento.rut_emisor != rut_emisor_envio {
            CodigoRecepcionDte::ErrorRutEmisor
        } else if self.documento.rut_receptor != receptor {
            CodigoRecepcionDte::ErrorRutReceptor
        } else {
            CodigoRecepcionDte::Recibido
        }
    }
}

impl EnvioRecibido {
    /// Reads an `EnvioDTE` in ISO-8859-1 or UTF-8.
    ///
    /// # Errors
    ///
    /// Returns [`Error`] when the file is not an `EnvioDTE` with a cover and at least one document;
    /// answer it with [`RecepcionEnvio::ilegible`].
    pub fn parse(xml: &[u8]) -> Result<Self, Error> {
        let document = Document::parse(xml)?;
        if document.root().local_name() != "EnvioDTE" {
            return Err(Error::Xml("root element is not <EnvioDTE>".into()));
        }
        let root = document.located_root();
        let set = root.child(required(root.element, "SetDTE")?);
        let caratula = required(set.element, "Caratula")?;
        let signature = find_signature(&root, set.element);
        let documentos = set
            .element
            .elements()
            .filter(|element| element.local_name() == "DTE")
            .map(|dte| read_dte(&document, &set.child(dte)))
            .collect::<Result<Vec<_>, _>>()?;
        if documentos.is_empty() {
            return Err(Error::Xml("envelope has no documents".into()));
        }
        Ok(Self {
            id: set.element.id().unwrap_or_default().to_string(),
            rut_emisor: Rut::parse(&required_text(caratula, "RutEmisor")?)?,
            rut_envia: Rut::parse(&required_text(caratula, "RutEnvia")?)?,
            rut_receptor: Rut::parse(&required_text(caratula, "RutReceptor")?)?,
            fch_resol: parse_date(&required_text(caratula, "FchResol")?)?,
            nro_resol: parse_number(&required_text(caratula, "NroResol")?, "NroResol")?,
            tmst_firma: required_text(caratula, "TmstFirmaEnv")?,
            digest: signature.as_ref().and_then(digest_value),
            firma: signature_state(&document, &set, signature.as_ref()),
            documentos,
        })
    }

    /// Returns the ID of the `<SetDTE>`.
    #[must_use]
    pub fn id(&self) -> &str {
        &self.id
    }

    /// Returns the issuer of the envelope.
    #[must_use]
    pub const fn rut_emisor(&self) -> &Rut {
        &self.rut_emisor
    }

    /// Returns the person who signed and sent it.
    #[must_use]
    pub const fn rut_envia(&self) -> &Rut {
        &self.rut_envia
    }

    /// Returns the taxpayer the envelope is addressed to.
    #[must_use]
    pub const fn rut_receptor(&self) -> &Rut {
        &self.rut_receptor
    }

    /// Returns the date of the SII resolution of the issuer.
    #[must_use]
    pub const fn fch_resol(&self) -> time::Date {
        self.fch_resol
    }

    /// Returns the number of the SII resolution of the issuer (`0` in certification).
    #[must_use]
    pub const fn nro_resol(&self) -> u32 {
        self.nro_resol
    }

    /// Returns the signing time as written (`YYYY-MM-DDTHH:MM:SS`, Chilean time).
    #[must_use]
    pub fn tmst_firma(&self) -> &str {
        &self.tmst_firma
    }

    /// Returns the digest in the envelope signature. With the issuer it tells a repeated envelope.
    #[must_use]
    pub fn digest(&self) -> Option<&str> {
        self.digest.as_deref()
    }

    /// Returns the state of the envelope signature.
    #[must_use]
    pub const fn firma(&self) -> EstadoFirma {
        self.firma
    }

    /// Returns the documents in the order they came.
    #[must_use]
    pub fn documentos(&self) -> &[DteRecibido] {
        &self.documentos
    }

    /// Returns the receipt code of the envelope when `receptor` is the company that reads it.
    ///
    /// It checks signature and receiver. The host adds what only it knows, such as
    /// [`CodigoRecepcionEnvio::Repetido`].
    #[must_use]
    pub fn evaluar(&self, receptor: Rut) -> CodigoRecepcionEnvio {
        if self.firma != EstadoFirma::Valida {
            CodigoRecepcionEnvio::ErrorFirma
        } else if self.rut_receptor != receptor {
            CodigoRecepcionEnvio::RutReceptorNoCorresponde
        } else {
            CodigoRecepcionEnvio::Recibido
        }
    }

    /// Builds the receipt of the envelope, with one code for each document when it is accepted.
    ///
    /// `nombre_archivo` is the name it came with and `cod_envio` the number the host gave it. A
    /// document that appears twice in the envelope is received only the first time.
    #[must_use]
    pub fn recepcion(
        &self,
        receptor: Rut,
        nombre_archivo: impl Into<String>,
        cod_envio: u32,
        clock: &dyn Clock,
    ) -> RecepcionEnvio {
        let estado = self.evaluar(receptor);
        let documentos = if estado == CodigoRecepcionEnvio::Recibido {
            self.evaluar_documentos(receptor)
        } else {
            Vec::new()
        };
        RecepcionEnvio {
            nombre_archivo: nombre_archivo.into(),
            fch_recep: format_timestamp(&clock.now()),
            cod_envio,
            envio_dte_id: self.id.clone(),
            digest: self.digest.clone(),
            rut_emisor: self.rut_emisor,
            rut_receptor: self.rut_receptor,
            estado,
            glosa: None,
            documentos,
        }
    }

    fn evaluar_documentos(&self, receptor: Rut) -> Vec<(DocumentoRef, CodigoRecepcionDte)> {
        let mut seen = Vec::new();
        self.documentos
            .iter()
            .map(|dte| {
                let documento = dte.documento.clone();
                let key = (documento.tipo, documento.folio, documento.rut_emisor);
                let codigo = match dte.evaluar(self.rut_emisor, receptor) {
                    CodigoRecepcionDte::Recibido if seen.contains(&key) => {
                        CodigoRecepcionDte::Repetido
                    }
                    codigo => codigo,
                };
                seen.push(key);
                (documento, codigo)
            })
            .collect()
    }
}

fn read_dte(document: &Document, dte: &Located<'_>) -> Result<DteRecibido, Error> {
    // `Documento` in most types; `Liquidacion` and `Exportaciones` have the same header.
    let content = dte
        .element
        .elements()
        .find(|element| element.child("Encabezado").is_some())
        .ok_or_else(|| Error::Xml("<DTE> has no document".into()))?;
    let encabezado = required(content, "Encabezado")?;
    let id_doc = required(encabezado, "IdDoc")?;
    let emisor = required(encabezado, "Emisor")?;
    let receptor = required(encabezado, "Receptor")?;
    let totales = required(encabezado, "Totales")?;
    let signature = find_signature(dte, content);
    Ok(DteRecibido {
        documento: DocumentoRef {
            tipo: parse_number(&required_text(id_doc, "TipoDTE")?, "TipoDTE")?,
            folio: parse_number(&required_text(id_doc, "Folio")?, "Folio")?,
            fch_emis: parse_date(&required_text(id_doc, "FchEmis")?)?,
            rut_emisor: Rut::parse(&required_text(emisor, "RUTEmisor")?)?,
            rut_receptor: Rut::parse(&required_text(receptor, "RUTRecep")?)?,
            monto_total: Monto::parse(&required_text(totales, "MntTotal")?)?,
        },
        razon_social_emisor: emisor
            .child_text("RznSoc")
            .or_else(|| emisor.child_text("RznSocEmisor"))
            .unwrap_or_default(),
        firma: signature_state(document, &dte.child(content), signature.as_ref()),
        ted: content
            .child("TED")
            .map(|ted| document.source(ted).to_string()),
        xml: document.source(dte.element).to_string(),
    })
}

/// Returns the signature next to `target` that refers to it, or else any signature in that place.
///
/// Only that position counts: a valid signature elsewhere in the file says nothing about `target`.
fn find_signature<'a>(parent: &Located<'a>, target: &Element) -> Option<Located<'a>> {
    let uri = target.id().map(|id| format!("#{id}"));
    let signatures: Vec<_> = parent
        .element
        .elements()
        .filter(|element| element.local_name() == "Signature")
        .collect();
    signatures
        .iter()
        .copied()
        .find(|signature| uri.is_some() && reference_uri(signature) == uri.as_deref())
        .or_else(|| signatures.first().copied())
        .map(|signature| parent.child(signature))
}

fn signature_state(
    document: &Document,
    target: &Located<'_>,
    signature: Option<&Located<'_>>,
) -> EstadoFirma {
    match signature {
        None => EstadoFirma::Ausente,
        Some(signature) if verify_pair(document, target, signature) => EstadoFirma::Valida,
        Some(_) => EstadoFirma::Invalida,
    }
}

fn digest_value(signature: &Located<'_>) -> Option<String> {
    let digest = signature
        .element
        .child("SignedInfo")?
        .child("Reference")?
        .child_text("DigestValue")?;
    Some(digest.split_whitespace().collect())
}

fn required<'a>(parent: &'a Element, name: &str) -> Result<&'a Element, Error> {
    parent
        .child(name)
        .ok_or_else(|| Error::Xml(format!("missing <{name}> in <{}>", parent.local_name())))
}

fn required_text(parent: &Element, name: &str) -> Result<String, Error> {
    required(parent, name).map(Element::text)
}

fn parse_number<T: std::str::FromStr>(raw: &str, field: &str) -> Result<T, Error> {
    raw.parse()
        .map_err(|_| Error::Xml(format!("<{field}> is not a valid number")))
}

// ---------------------------------------------------------------------------------------------
// Codes
// ---------------------------------------------------------------------------------------------

/// `EstadoRecepEnv`: how an envelope was received.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CodigoRecepcionEnvio {
    /// 0.
    Recibido,
    /// 1: it does not follow the schema.
    ErrorSchema,
    /// 2: its signature is not valid.
    ErrorFirma,
    /// 3: it is addressed to another taxpayer.
    RutReceptorNoCorresponde,
    /// 90: the host had already received it.
    Repetido,
    /// 91: it could not be read.
    Ilegible,
    /// 99.
    Otros,
}

impl CodigoRecepcionEnvio {
    /// Returns the SII code.
    #[must_use]
    pub const fn code(self) -> u8 {
        match self {
            Self::Recibido => 0,
            Self::ErrorSchema => 1,
            Self::ErrorFirma => 2,
            Self::RutReceptorNoCorresponde => 3,
            Self::Repetido => 90,
            Self::Ilegible => 91,
            Self::Otros => 99,
        }
    }

    /// Returns the text the SII gives to the code.
    #[must_use]
    pub const fn glosa(self) -> &'static str {
        match self {
            Self::Recibido => "Envio Recibido Conforme",
            Self::ErrorSchema => "Envio Rechazado - Error de Schema",
            Self::ErrorFirma => "Envio Rechazado - Error de Firma",
            Self::RutReceptorNoCorresponde => "Envio Rechazado - RUT Receptor No Corresponde",
            Self::Repetido => "Envio Rechazado - Archivo Repetido",
            Self::Ilegible => "Envio Rechazado - Archivo Ilegible",
            Self::Otros => "Envio Rechazado - Otros",
        }
    }
}

/// `EstadoRecepDTE`: how each document of an envelope was received.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CodigoRecepcionDte {
    /// 0.
    Recibido,
    /// 1: its signature is not valid.
    ErrorFirma,
    /// 2: its issuer is not the one of the envelope.
    ErrorRutEmisor,
    /// 3: it is addressed to another taxpayer.
    ErrorRutReceptor,
    /// 4: it had already been received.
    Repetido,
    /// 99.
    Otros,
}

impl CodigoRecepcionDte {
    /// Returns the SII code.
    #[must_use]
    pub const fn code(self) -> u8 {
        match self {
            Self::Recibido => 0,
            Self::ErrorFirma => 1,
            Self::ErrorRutEmisor => 2,
            Self::ErrorRutReceptor => 3,
            Self::Repetido => 4,
            Self::Otros => 99,
        }
    }

    /// Returns the text the SII gives to the code.
    #[must_use]
    pub const fn glosa(self) -> &'static str {
        match self {
            Self::Recibido => "DTE Recibido OK",
            Self::ErrorFirma => "DTE No Recibido - Error de Firma",
            Self::ErrorRutEmisor => "DTE No Recibido - Error en RUT Emisor",
            Self::ErrorRutReceptor => "DTE No Recibido - Error en RUT Receptor",
            Self::Repetido => "DTE No Recibido - DTE Repetido",
            Self::Otros => "DTE No Recibido - Otros",
        }
    }
}

/// `EstadoDTE`: the commercial answer to a document.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CodigoResultadoDte {
    /// 0.
    Aceptado,
    /// 1: accepted, with differences that must be explained.
    AceptadoConDiscrepancias,
    /// 2: rejected, with the reason.
    Rechazado,
}

impl CodigoResultadoDte {
    /// Returns the SII code.
    #[must_use]
    pub const fn code(self) -> u8 {
        match self {
            Self::Aceptado => 0,
            Self::AceptadoConDiscrepancias => 1,
            Self::Rechazado => 2,
        }
    }

    /// Returns the text the SII gives to the code.
    #[must_use]
    pub const fn glosa(self) -> &'static str {
        match self {
            Self::Aceptado => "DTE Aceptado OK",
            Self::AceptadoConDiscrepancias => "DTE Aceptado con Discrepancia",
            Self::Rechazado => "DTE Rechazado",
        }
    }
}

// ---------------------------------------------------------------------------------------------
// RespuestaDTE
// ---------------------------------------------------------------------------------------------

/// Who answers whom, and who to talk to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CaratulaRespuesta {
    /// Company that answers.
    pub rut_responde: Rut,
    /// Company that receives the answer: the issuer of the documents.
    pub rut_recibe: Rut,
    /// Number the host gives to the answer. `EnvioRecibos` does not carry it.
    pub id_respuesta: u32,
    /// Contact name (up to 40 characters).
    pub nombre_contacto: Option<String>,
    /// Contact phone (up to 40 characters).
    pub fono_contacto: Option<String>,
    /// Contact mail (up to 80 characters).
    pub mail_contacto: Option<String>,
}

impl CaratulaRespuesta {
    /// Creates a cover without contact data.
    #[must_use]
    pub const fn nueva(rut_responde: Rut, rut_recibe: Rut, id_respuesta: u32) -> Self {
        Self {
            rut_responde,
            rut_recibe,
            id_respuesta,
            nombre_contacto: None,
            fono_contacto: None,
            mail_contacto: None,
        }
    }
}

/// `RecepcionEnvio`: receipt of one envelope (RF-02).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecepcionEnvio {
    nombre_archivo: String,
    fch_recep: String,
    cod_envio: u32,
    envio_dte_id: String,
    digest: Option<String>,
    rut_emisor: Rut,
    rut_receptor: Rut,
    estado: CodigoRecepcionEnvio,
    glosa: Option<String>,
    documentos: Vec<(DocumentoRef, CodigoRecepcionDte)>,
}

impl RecepcionEnvio {
    /// Receipt of a file that [`EnvioRecibido::parse`] could not read.
    ///
    /// The host tells who sent it, because the file does not say it in a usable way.
    #[must_use]
    pub fn ilegible(
        rut_emisor: Rut,
        rut_receptor: Rut,
        nombre_archivo: impl Into<String>,
        cod_envio: u32,
        clock: &dyn Clock,
    ) -> Self {
        Self {
            nombre_archivo: nombre_archivo.into(),
            fch_recep: format_timestamp(&clock.now()),
            cod_envio,
            envio_dte_id: "0".to_string(),
            digest: None,
            rut_emisor,
            rut_receptor,
            estado: CodigoRecepcionEnvio::Ilegible,
            glosa: None,
            documentos: Vec::new(),
        }
    }

    /// Replaces the code, for what only the host knows (for example, a repeated file).
    ///
    /// A rejected envelope carries no documents.
    #[must_use]
    pub fn con_estado(mut self, estado: CodigoRecepcionEnvio) -> Self {
        if estado != CodigoRecepcionEnvio::Recibido {
            self.documentos.clear();
        }
        self.estado = estado;
        self
    }

    /// Replaces the text of the code with a more precise one (up to 256 characters).
    #[must_use]
    pub fn con_glosa(mut self, glosa: impl Into<String>) -> Self {
        self.glosa = Some(glosa.into());
        self
    }

    /// Replaces the code of one document, for example one received earlier in another envelope.
    #[must_use]
    pub fn con_estado_dte(mut self, tipo: u16, folio: u64, estado: CodigoRecepcionDte) -> Self {
        for (documento, codigo) in &mut self.documentos {
            if documento.tipo == tipo && documento.folio == folio {
                *codigo = estado;
            }
        }
        self
    }

    /// Returns the code of the envelope.
    #[must_use]
    pub const fn estado(&self) -> CodigoRecepcionEnvio {
        self.estado
    }

    /// Returns the documents with their codes.
    #[must_use]
    pub fn documentos(&self) -> &[(DocumentoRef, CodigoRecepcionDte)] {
        &self.documentos
    }
}

/// `ResultadoDTE`: commercial answer to one document (RF-03).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResultadoDte {
    documento: DocumentoRef,
    cod_envio: u32,
    estado: CodigoResultadoDte,
    glosa: Option<String>,
}

impl ResultadoDte {
    /// Accepts a document. `cod_envio` is the number of the receipt of its envelope.
    #[must_use]
    pub const fn aceptar(documento: DocumentoRef, cod_envio: u32) -> Self {
        Self {
            documento,
            cod_envio,
            estado: CodigoResultadoDte::Aceptado,
            glosa: None,
        }
    }

    /// Accepts a document and explains the differences.
    #[must_use]
    pub fn aceptar_con_discrepancias(
        documento: DocumentoRef,
        cod_envio: u32,
        motivo: impl Into<String>,
    ) -> Self {
        Self {
            documento,
            cod_envio,
            estado: CodigoResultadoDte::AceptadoConDiscrepancias,
            glosa: Some(motivo.into()),
        }
    }

    /// Rejects a document and says why.
    #[must_use]
    pub fn rechazar(documento: DocumentoRef, cod_envio: u32, motivo: impl Into<String>) -> Self {
        Self {
            documento,
            cod_envio,
            estado: CodigoResultadoDte::Rechazado,
            glosa: Some(motivo.into()),
        }
    }
}

/// `RespuestaDTE` ready to sign: the receipt of an envelope or the results of its documents.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RespuestaDte {
    caratula: CaratulaRespuesta,
    detalle: DetalleRespuesta,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum DetalleRespuesta {
    Recepcion(Box<RecepcionEnvio>),
    Resultados(Vec<ResultadoDte>),
}

impl RespuestaDte {
    /// Answer with the receipt of one envelope (RF-02).
    #[must_use]
    pub fn recepcion_envio(caratula: CaratulaRespuesta, recepcion: RecepcionEnvio) -> Self {
        Self {
            caratula,
            detalle: DetalleRespuesta::Recepcion(Box::new(recepcion)),
        }
    }

    /// Answer with the commercial result of one or more documents (RF-03).
    #[must_use]
    pub const fn resultados(caratula: CaratulaRespuesta, resultados: Vec<ResultadoDte>) -> Self {
        Self {
            caratula,
            detalle: DetalleRespuesta::Resultados(resultados),
        }
    }

    /// Builds and signs the answer. The bytes are ISO-8859-1, ready to send.
    ///
    /// # Errors
    ///
    /// Returns [`Error::DteValidation`] when there are no results or more than 1000, a rejection or
    /// a discrepancy has no reason, or a text is too long; and [`Error`] if signing fails.
    pub fn firmar(
        &self,
        clock: &dyn Clock,
        signer: &dyn Signer,
        cert: &dyn Certificate,
        options: SignatureOptions,
    ) -> Result<Vec<u8>, Error> {
        let xml = self.build(clock)?;
        let output = sign_targeting_before(
            xml.as_bytes(),
            RESULTADO_ID,
            "</RespuestaDTE>",
            signer,
            cert,
            options,
        )?;
        to_iso_8859_1(&output)
    }

    /// Builds the answer without signing it, in ISO-8859-1.
    ///
    /// # Errors
    ///
    /// Same as [`RespuestaDte::firmar`], except for signing.
    pub fn to_xml(&self, clock: &dyn Clock) -> Result<Vec<u8>, Error> {
        self.build(clock).map(|xml| encode_iso_8859_1(&xml))
    }

    fn build(&self, clock: &dyn Clock) -> Result<String, Error> {
        let nro_detalles = match &self.detalle {
            DetalleRespuesta::Recepcion(_) => 1,
            DetalleRespuesta::Resultados(resultados) => resultados.len(),
        };
        check_count(nro_detalles)?;
        // Writing to a String is infallible in the whole module.
        let mut out = String::new();
        let _ = write!(
            out,
            "{XML_DECLARATION}<RespuestaDTE {ROOT_ATTRIBUTES} RespuestaEnvioDTE_v10.xsd\" version=\"1.0\"><Resultado ID=\"{RESULTADO_ID}\"><Caratula version=\"1.0\"><RutResponde>{responde}</RutResponde><RutRecibe>{recibe}</RutRecibe><IdRespuesta>{id}</IdRespuesta><NroDetalles>{nro_detalles}</NroDetalles>",
            responde = self.caratula.rut_responde,
            recibe = self.caratula.rut_recibe,
            id = self.caratula.id_respuesta,
        );
        write_contacto(&mut out, &self.caratula)?;
        let _ = write!(
            out,
            "<TmstFirmaResp>{}</TmstFirmaResp></Caratula>",
            format_timestamp(&clock.now())
        );
        match &self.detalle {
            DetalleRespuesta::Recepcion(recepcion) => write_recepcion(&mut out, recepcion)?,
            DetalleRespuesta::Resultados(resultados) => {
                for resultado in resultados {
                    write_resultado(&mut out, resultado)?;
                }
            }
        }
        out.push_str("</Resultado></RespuestaDTE>");
        Ok(out)
    }
}

fn write_recepcion(out: &mut String, recepcion: &RecepcionEnvio) -> Result<(), Error> {
    out.push_str("<RecepcionEnvio>");
    write_text(out, "NmbEnvio", &recepcion.nombre_archivo, 80)?;
    let _ = write!(
        out,
        "<FchRecep>{}</FchRecep><CodEnvio>{}</CodEnvio>",
        recepcion.fch_recep, recepcion.cod_envio
    );
    write_text(out, "EnvioDTEID", &recepcion.envio_dte_id, 80)?;
    if let Some(digest) = &recepcion.digest {
        write_text(out, "Digest", digest, 44)?;
    }
    let _ = write!(
        out,
        "<RutEmisor>{}</RutEmisor><RutReceptor>{}</RutReceptor><EstadoRecepEnv>{}</EstadoRecepEnv>",
        recepcion.rut_emisor,
        recepcion.rut_receptor,
        recepcion.estado.code()
    );
    let glosa = recepcion
        .glosa
        .as_deref()
        .unwrap_or_else(|| recepcion.estado.glosa());
    write_text(out, "RecepEnvGlosa", glosa, 256)?;
    if !recepcion.documentos.is_empty() {
        let _ = write!(out, "<NroDTE>{}</NroDTE>", recepcion.documentos.len());
    }
    for (documento, codigo) in &recepcion.documentos {
        out.push_str("<RecepcionDTE>");
        write_documento(out, documento, "TipoDTE");
        let _ = write!(
            out,
            "<EstadoRecepDTE>{}</EstadoRecepDTE><RecepDTEGlosa>{}</RecepDTEGlosa></RecepcionDTE>",
            codigo.code(),
            codigo.glosa()
        );
    }
    out.push_str("</RecepcionEnvio>");
    Ok(())
}

fn write_resultado(out: &mut String, resultado: &ResultadoDte) -> Result<(), Error> {
    if resultado
        .glosa
        .as_deref()
        .is_some_and(|motivo| motivo.trim().is_empty())
    {
        return Err(Error::DteValidation(
            "a rejection or a discrepancy needs a reason".into(),
        ));
    }
    out.push_str("<ResultadoDTE>");
    write_documento(out, &resultado.documento, "TipoDTE");
    let _ = write!(
        out,
        "<CodEnvio>{}</CodEnvio><EstadoDTE>{}</EstadoDTE>",
        resultado.cod_envio,
        resultado.estado.code()
    );
    let glosa = resultado
        .glosa
        .as_deref()
        .unwrap_or_else(|| resultado.estado.glosa());
    write_text(out, "EstadoDTEGlosa", glosa, 256)?;
    out.push_str("</ResultadoDTE>");
    Ok(())
}

// ---------------------------------------------------------------------------------------------
// EnvioRecibos
// ---------------------------------------------------------------------------------------------

/// Receipt of the goods or services of one document (RF-04, Ley 19.983).
///
/// Signing it is a legal act of the company that received them: the host must only build it when a
/// person with that power confirms the delivery.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Recibo {
    /// Document the goods or services came with.
    pub documento: DocumentoRef,
    /// Place where they were received (up to 80 characters).
    pub recinto: String,
    /// Person who signs the receipt.
    pub rut_firma: Rut,
}

/// `EnvioRecibos`: set of signed receipts for one issuer (RF-04).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EnvioRecibos {
    caratula: CaratulaRespuesta,
    recibos: Vec<Recibo>,
}

impl EnvioRecibos {
    /// Creates a set with its receipts. `id_respuesta` of the cover is not used here.
    #[must_use]
    pub const fn nuevo(caratula: CaratulaRespuesta, recibos: Vec<Recibo>) -> Self {
        Self { caratula, recibos }
    }

    /// Builds the set, signing each receipt and then the whole. The bytes are ISO-8859-1.
    ///
    /// # Errors
    ///
    /// Returns [`Error::DteValidation`] when there are no receipts or more than 1000, a document
    /// does not accept one or is repeated, or a text is empty or too long; and [`Error`] if signing
    /// fails.
    pub fn firmar(
        &self,
        clock: &dyn Clock,
        signer: &dyn Signer,
        cert: &dyn Certificate,
        options: SignatureOptions,
    ) -> Result<Vec<u8>, Error> {
        check_count(self.recibos.len())?;
        let timestamp = format_timestamp(&clock.now());
        let mut out = String::new();
        let _ = write!(
            out,
            "{XML_DECLARATION}<EnvioRecibos {ROOT_ATTRIBUTES} EnvioRecibos_v10.xsd\" version=\"1.0\"><SetRecibos ID=\"{SET_RECIBOS_ID}\"><Caratula version=\"1.0\"><RutResponde>{}</RutResponde><RutRecibe>{}</RutRecibe>",
            self.caratula.rut_responde, self.caratula.rut_recibe,
        );
        write_contacto(&mut out, &self.caratula)?;
        let _ = write!(out, "<TmstFirmaEnv>{timestamp}</TmstFirmaEnv></Caratula>");
        let mut ids = Vec::with_capacity(self.recibos.len());
        for recibo in &self.recibos {
            let id = format!("R{}T{}", recibo.documento.folio, recibo.documento.tipo);
            if ids.contains(&id) {
                return Err(Error::DteValidation(format!("receipt {id} is repeated")));
            }
            let xml = build_recibo(recibo, &id, &timestamp)?;
            let recibo_xml =
                sign_targeting_before(xml.as_bytes(), &id, "</Recibo>", signer, cert, options)?;
            out.push_str(std::str::from_utf8(&recibo_xml).map_err(|e| Error::Xml(e.to_string()))?);
            ids.push(id);
        }
        out.push_str("</SetRecibos></EnvioRecibos>");
        let envelope = sign_targeting_before(
            out.as_bytes(),
            SET_RECIBOS_ID,
            "</EnvioRecibos>",
            signer,
            cert,
            options,
        )?;
        to_iso_8859_1(&envelope)
    }
}

/// `<Recibo>` declares every namespace of the envelope, so its signature is the same in both.
fn build_recibo(recibo: &Recibo, id: &str, timestamp: &str) -> Result<String, Error> {
    if !TIPOS_CON_RECIBO.contains(&recibo.documento.tipo) {
        return Err(Error::DteValidation(format!(
            "document type {} has no receipt of goods or services",
            recibo.documento.tipo
        )));
    }
    let mut out = format!(
        "<Recibo xmlns=\"http://www.sii.cl/SiiDte\" xmlns:xsi=\"http://www.w3.org/2001/XMLSchema-instance\" version=\"1.0\"><DocumentoRecibo ID=\"{id}\">"
    );
    write_documento(&mut out, &recibo.documento, "TipoDoc");
    write_text(&mut out, "Recinto", &recibo.recinto, 80)?;
    let _ = write!(
        out,
        "<RutFirma>{}</RutFirma><Declaracion>{DECLARACION_RECIBO}</Declaracion><TmstFirmaRecibo>{timestamp}</TmstFirmaRecibo></DocumentoRecibo></Recibo>",
        recibo.rut_firma
    );
    Ok(out)
}

// ---------------------------------------------------------------------------------------------
// Shared writing
// ---------------------------------------------------------------------------------------------

fn write_documento(out: &mut String, documento: &DocumentoRef, type_tag: &str) {
    let _ = write!(
        out,
        "<{type_tag}>{}</{type_tag}><Folio>{}</Folio><FchEmis>{}</FchEmis><RUTEmisor>{}</RUTEmisor><RUTRecep>{}</RUTRecep><MntTotal>{}</MntTotal>",
        documento.tipo,
        documento.folio,
        format_date(&documento.fch_emis),
        documento.rut_emisor,
        documento.rut_receptor,
        documento.monto_total.as_pesos(),
    );
}

fn write_contacto(out: &mut String, caratula: &CaratulaRespuesta) -> Result<(), Error> {
    for (tag, value, max) in [
        ("NmbContacto", &caratula.nombre_contacto, 40),
        ("FonoContacto", &caratula.fono_contacto, 40),
        ("MailContacto", &caratula.mail_contacto, 80),
    ] {
        if let Some(value) = value {
            write_text(out, tag, value, max)?;
        }
    }
    Ok(())
}

/// Writes a mandatory text, rejecting instead of cutting: a cut reason can say something else.
fn write_text(out: &mut String, tag: &str, value: &str, max: usize) -> Result<(), Error> {
    let value = value.trim();
    if value.is_empty() || value.chars().count() > max || value.chars().any(char::is_control) {
        return Err(Error::DteValidation(format!(
            "<{tag}> must have 1 to {max} characters in one line"
        )));
    }
    let _ = write!(out, "<{tag}>{}</{tag}>", escape(value));
    Ok(())
}

fn check_count(count: usize) -> Result<(), Error> {
    if (1..=MAX_DETALLES).contains(&count) {
        Ok(())
    } else {
        Err(Error::DteValidation(format!(
            "expected 1 to {MAX_DETALLES} entries, got {count}"
        )))
    }
}

fn to_iso_8859_1(xml: &[u8]) -> Result<Vec<u8>, Error> {
    std::str::from_utf8(xml)
        .map(encode_iso_8859_1)
        .map_err(|e| Error::Xml(e.to_string()))
}
