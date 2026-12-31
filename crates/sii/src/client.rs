//! High-level Chilean SII client orchestrating authentication, upload, and status checks.
//!
//! Implements the complete communication lifecycle with the SII (`docs/md/dte-spec.md` §7, RF-02, ADR-04):
//! 1. Seed acquisition and token exchange ([`SiiClient::obtener_token`]).
//! 2. Envelope upload via multipart HTTP POST ([`SiiClient::enviar`]).
//! 3. Asynchronous status query by Track ID ([`SiiClient::estado`]).
//!
//! Note that in accordance with ADR-04, document or envelope rejection by the SII
//! is returned as a domain value ([`ResultadoUpload::Rechazado`] at upload time,
//! [`EstadoEnvio::Rechazado`] when querying the status), not an [`Error`].
//!
//! Only signed envelopes are uploaded: an envelope whose root does not end with an
//! enveloped `<Signature>` is refused with [`Error::EnvioSinFirma`] before any request.

use crate::auth::{Semilla, SolicitudToken, Token};
use crate::codes::Ambiente;
use crate::envio::{EnvioBoleta, EnvioDte};
use crate::error::{Error, Result};
use crate::signature::{Certificate, Signer};
use crate::transport::{Request, Transport};
use crate::types::Rut;
use crate::xml_doc::{decode, to_declared_encoding};
use quick_xml::events::Event;
use quick_xml::reader::Reader;
use std::fmt;
use std::sync::RwLock;

/// Tracking identifier assigned by the Chilean SII upon receiving an envelope upload.
#[derive(Clone, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct TrackId(String);

impl TrackId {
    /// Creates a new `TrackId` from a string representation.
    pub fn new(id: impl Into<String>) -> Self {
        Self(id.into().trim().to_string())
    }

    /// Creates a new `TrackId` from a numeric 64-bit integer.
    #[must_use]
    pub fn from_u64(id: u64) -> Self {
        Self(id.to_string())
    }

    /// Returns a string slice of the Track ID.
    #[inline]
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// Parses the Track ID into a `u64` numeric value if possible.
    #[must_use]
    pub fn as_u64(&self) -> Option<u64> {
        self.0.parse().ok()
    }
}

impl AsRef<str> for TrackId {
    #[inline]
    fn as_ref(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for TrackId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}

impl fmt::Debug for TrackId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("TrackId").field(&self.0).finish()
    }
}

impl From<u64> for TrackId {
    #[inline]
    fn from(id: u64) -> Self {
        Self::from_u64(id)
    }
}

impl From<&str> for TrackId {
    #[inline]
    fn from(s: &str) -> Self {
        Self::new(s)
    }
}

impl From<String> for TrackId {
    #[inline]
    fn from(s: String) -> Self {
        Self::new(s)
    }
}

impl From<&TrackId> for TrackId {
    #[inline]
    fn from(id: &TrackId) -> Self {
        id.clone()
    }
}

/// Detailed metadata returned by the SII when querying an upload status.
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct DetalleEnvio {
    /// Track ID associated with the query.
    pub track_id: Option<TrackId>,
    /// SII status code (e.g. "EPR", "REC", "SOK", "RCT", "RFR", "-11").
    pub estado: String,
    /// Human-readable descriptive explanation from the SII.
    pub glosa: String,
    /// DTE type code if present in the summary response.
    pub tipo_docto: Option<u16>,
    /// Count of informed documents in the envelope.
    pub informados: Option<u32>,
    /// Count of accepted documents in the envelope.
    pub aceptados: Option<u32>,
    /// Count of rejected documents in the envelope.
    pub rechazados: Option<u32>,
    /// Count of accepted documents with repairs/observations.
    pub reparos: Option<u32>,
    /// Attention/reference identifier from the SII response header.
    pub num_atencion: Option<String>,
    /// Answer of the SII as it came, for audit purposes: unescaped XML, or JSON from the boleta service.
    pub raw_xml: Option<String>,
}

/// Upload rejection returned by the SII in `RECEPCIONDTE` (`STATUS` other than 0).
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct RechazoUpload {
    /// SII `STATUS` code (e.g. "1", "5", "7").
    pub status: String,
    /// Explanation from the SII (`DETAIL`/`ERROR`/`GLOSA`), empty if none was sent.
    pub glosa: String,
}

/// Outcome of an envelope upload (`DTEUpload`), a domain value per ADR-04.
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum ResultadoUpload {
    /// The SII received the envelope (`STATUS` 0) and assigned a [`TrackId`].
    Recibido(TrackId),
    /// The SII rejected the upload (`STATUS` other than 0).
    Rechazado(RechazoUpload),
}

impl ResultadoUpload {
    /// Returns `true` if the upload was rejected by the SII.
    #[inline]
    #[must_use]
    pub const fn is_rechazado(&self) -> bool {
        matches!(self, Self::Rechazado(_))
    }

    /// Returns the assigned [`TrackId`] if the envelope was received.
    #[must_use]
    pub const fn track_id(&self) -> Option<&TrackId> {
        match self {
            Self::Recibido(id) => Some(id),
            Self::Rechazado(_) => None,
        }
    }

    /// Returns the rejection details if the upload was rejected.
    #[must_use]
    pub const fn rechazo(&self) -> Option<&RechazoUpload> {
        match self {
            Self::Recibido(_) => None,
            Self::Rechazado(r) => Some(r),
        }
    }
}

/// Processing status of an envelope submitted to the Chilean SII (ADR-04).
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum EstadoEnvio {
    /// The SII finished and every document is valid, some perhaps with repairs.
    Aceptado(DetalleEnvio),
    /// Envelope or contained documents were rejected by the SII.
    Rechazado(DetalleEnvio),
    /// Envelope is queued or currently undergoing processing.
    EnProceso(DetalleEnvio),
}

impl EstadoEnvio {
    /// Returns `true` if the status is [`EstadoEnvio::Aceptado`].
    #[inline]
    #[must_use]
    pub const fn is_aceptado(&self) -> bool {
        matches!(self, Self::Aceptado(_))
    }

    /// Returns `true` if the status is [`EstadoEnvio::Rechazado`].
    #[inline]
    #[must_use]
    pub const fn is_rechazado(&self) -> bool {
        matches!(self, Self::Rechazado(_))
    }

    /// Returns `true` if the status is [`EstadoEnvio::EnProceso`].
    #[inline]
    #[must_use]
    pub const fn is_en_proceso(&self) -> bool {
        matches!(self, Self::EnProceso(_))
    }

    /// Returns a reference to the inner [`DetalleEnvio`].
    #[must_use]
    pub const fn detalle(&self) -> &DetalleEnvio {
        match self {
            Self::Aceptado(d) | Self::Rechazado(d) | Self::EnProceso(d) => d,
        }
    }

    /// Returns the SII status code string (e.g. "EPR", "REC", "RCT").
    #[inline]
    #[must_use]
    pub fn codigo(&self) -> &str {
        &self.detalle().estado
    }

    /// Returns the descriptive glosa explanation string.
    #[inline]
    #[must_use]
    pub fn glosa(&self) -> &str {
        &self.detalle().glosa
    }
}

/// High-level client for interacting with Chilean SII Web Services and endpoints.
pub struct SiiClient<T: Transport> {
    ambiente: Ambiente,
    transport: T,
    rut_emisor: RwLock<Option<Rut>>,
}

impl<T: Transport> SiiClient<T> {
    /// Creates a new `SiiClient` targeting the specified environment using `transport`.
    pub fn new(ambiente: Ambiente, transport: T) -> Self {
        Self {
            ambiente,
            transport,
            rut_emisor: RwLock::new(None),
        }
    }

    /// Configures a default company RUT (`RutEmisor`) for status queries.
    #[must_use]
    pub fn with_rut(self, rut: Rut) -> Self {
        self.set_rut_emisor(rut);
        self
    }

    /// Returns the target execution environment.
    #[inline]
    #[must_use]
    pub const fn ambiente(&self) -> Ambiente {
        self.ambiente
    }

    /// Returns a reference to the underlying transport instance.
    #[inline]
    #[must_use]
    pub const fn transport(&self) -> &T {
        &self.transport
    }

    /// Sets or updates the remembered company RUT.
    pub fn set_rut_emisor(&self, rut: Rut) {
        if let Ok(mut lock) = self.rut_emisor.write() {
            *lock = Some(rut);
        }
    }

    /// Returns the currently remembered company RUT, if set.
    #[must_use]
    pub fn rut_emisor(&self) -> Option<Rut> {
        if let Ok(lock) = self.rut_emisor.read() {
            *lock
        } else {
            None
        }
    }

    /// Acquires a fresh authentication seed from the SII (`CrSeed.jws`).
    ///
    /// # Errors
    ///
    /// Returns [`Error`] if the network request fails or the SII returns an error status.
    pub fn obtener_semilla(&self) -> Result<Semilla> {
        let req = Request::get(self.ambiente.seed_url());
        let resp = self.transport.send(&req)?;
        let semilla = Semilla::parse_xml(&resp.body)?;
        #[cfg(feature = "tracing")]
        tracing::debug!(ambiente = ?self.ambiente, "acquired SII authentication seed");
        Ok(semilla)
    }

    /// Exchanges a digitally signed token request (`SolicitudToken`) for a session [`Token`].
    ///
    /// # Errors
    ///
    /// Returns [`Error`] if the network request fails or token creation is rejected.
    pub fn obtener_token_con_solicitud(&self, solicitud: &SolicitudToken) -> Result<Token> {
        let req = Request::post(self.ambiente.token_url(), solicitud.as_bytes().to_vec())
            .with_header("Content-Type", "application/xml; charset=UTF-8");
        let resp = self.transport.send(&req)?;
        let token = Token::parse_xml(&resp.body)?;
        #[cfg(feature = "tracing")]
        tracing::info!(ambiente = ?self.ambiente, "obtained SII session token");
        Ok(token)
    }

    /// Performs the full seed acquisition and token exchange flow.
    ///
    /// # Errors
    ///
    /// Returns [`Error`] if seed acquisition, digital signing, or token exchange fails.
    pub fn obtener_token(&self, signer: &dyn Signer, cert: &dyn Certificate) -> Result<Token> {
        let semilla = self.obtener_semilla()?;
        let solicitud = semilla.firmar(signer, cert)?;
        self.obtener_token_con_solicitud(&solicitud)
    }

    /// Submits a signed [`EnvioDte`] envelope to the SII.
    ///
    /// The envelope must carry its signed XML (see [`EnvioDte::with_signed_xml`]);
    /// an unsigned envelope is never uploaded.
    ///
    /// # Errors
    ///
    /// Returns [`Error::EnvioSinFirma`] (without sending anything) if no signed XML is
    /// attached or it lacks the envelope signature, and [`Error`] if transport fails or
    /// the response is malformed. A rejection by the SII is `Ok(`[`ResultadoUpload::Rechazado`]`)`.
    pub fn enviar(&self, envio: &EnvioDte, token: &Token) -> Result<ResultadoUpload> {
        let xml = envio.signed_xml().ok_or(Error::EnvioSinFirma)?;
        self.enviar_raw(*envio.rut_envia(), *envio.rut_emisor(), xml, token)
    }

    /// Submits a signed [`EnvioBoleta`] envelope through `DTEUpload`.
    ///
    /// Only for certification: in production the SII receives boletas through their own service,
    /// [`crate::BoletaClient`], with another token. Same contract as [`SiiClient::enviar`].
    ///
    /// # Errors
    ///
    /// Returns [`Error::EnvioSinFirma`] (without sending anything) if no signed XML is
    /// attached or it lacks the envelope signature, and [`Error`] if transport fails or
    /// the response is malformed. A rejection by the SII is `Ok(`[`ResultadoUpload::Rechazado`]`)`.
    pub fn enviar_boleta(&self, envio: &EnvioBoleta, token: &Token) -> Result<ResultadoUpload> {
        let xml = envio.signed_xml().ok_or(Error::EnvioSinFirma)?;
        self.enviar_raw(*envio.rut_envia(), *envio.rut_emisor(), xml, token)
    }

    /// Submits raw signed envelope XML using standard multipart upload (`DTEUpload`).
    ///
    /// The last child of the XML root must be the enveloped `<Signature>` of the
    /// envelope (as produced by [`EnvioDte::firmar`]); otherwise nothing is sent.
    ///
    /// # Errors
    ///
    /// Returns [`Error::EnvioSinFirma`] (without sending anything) if the envelope is not
    /// signed, [`Error::Transport`] if network transmission fails and [`Error::Xml`] if
    /// the response is malformed. A rejection by the SII (`STATUS` other than 0) is
    /// `Ok(`[`ResultadoUpload::Rechazado`]`)` (ADR-04).
    pub fn enviar_raw(
        &self,
        rut_sender: Rut,
        rut_company: Rut,
        xml: &[u8],
        token: &Token,
    ) -> Result<ResultadoUpload> {
        let text = decode(xml)?;
        if !has_root_signature(text.as_bytes()) {
            #[cfg(feature = "tracing")]
            tracing::warn!(ambiente = ?self.ambiente, "refused to upload unsigned envelope");
            return Err(Error::EnvioSinFirma);
        }
        self.set_rut_emisor(rut_company);
        let boundary = "---------------------------sii_sdk_boundary_2026";
        let body = build_multipart_upload_body(
            boundary,
            rut_sender,
            rut_company,
            &to_declared_encoding(xml),
        );

        let content_type = format!("multipart/form-data; boundary={boundary}");
        let cookie = format!("TOKEN={}", token.as_str());

        let req = Request::post(self.ambiente.upload_url(), body)
            .with_header("Content-Type", content_type)
            .with_header("Cookie", cookie)
            .with_header(
                "User-Agent",
                "Mozilla/4.0 (compatible; PROG 1.0; YComp 5.0)",
            );

        let resp = self.transport.send(&req)?;
        let resultado = parse_upload_response(&resp.body)?;
        #[cfg(feature = "tracing")]
        match &resultado {
            ResultadoUpload::Recibido(track_id) => {
                tracing::info!(
                    ambiente = ?self.ambiente,
                    rut_emisor = %rut_company,
                    track_id = %track_id,
                    resultado = "recibido",
                    "uploaded envelope to SII"
                );
            }
            ResultadoUpload::Rechazado(rechazo) => {
                tracing::warn!(
                    ambiente = ?self.ambiente,
                    rut_emisor = %rut_company,
                    status = %rechazo.status,
                    resultado = "rechazado",
                    "SII rejected envelope upload"
                );
            }
        }
        Ok(resultado)
    }

    /// Queries the processing status of an envelope by its [`TrackId`].
    ///
    /// Uses the company RUT configured via [`SiiClient::with_rut`] or remembered from
    /// the most recent [`SiiClient::enviar`] call.
    ///
    /// # Errors
    ///
    /// Returns [`Error`] if no company RUT is available or network transmission fails.
    pub fn estado(&self, track_id: impl Into<TrackId>, token: &Token) -> Result<EstadoEnvio> {
        let rut = self.rut_emisor().ok_or_else(|| {
            Error::Transport(
                "no company RUT configured for status query; use with_rut or estado_con_rut"
                    .to_string(),
            )
        })?;
        self.estado_con_rut(rut, track_id, token)
    }

    /// Queries the processing status of an envelope with an explicit company RUT (`QueryEstUp.jws`).
    ///
    /// Note that rejection by the SII is returned as `Ok` containing [`EstadoEnvio::Rechazado`] (ADR-04).
    ///
    /// # Errors
    ///
    /// Returns [`Error::Transport`] if network transmission or communication fails.
    pub fn estado_con_rut(
        &self,
        rut_company: Rut,
        track_id: impl Into<TrackId>,
        token: &Token,
    ) -> Result<EstadoEnvio> {
        let tid = track_id.into();
        let soap_body =
            build_soap_query_est_up(self.ambiente.query_status_url(), rut_company, &tid, token);

        let req = Request::post(self.ambiente.query_status_url(), soap_body.into_bytes())
            .with_header("Content-Type", "text/xml; charset=UTF-8")
            .with_header("SOAPAction", "\"\"");

        let resp = self.transport.send(&req)?;
        let estado = parse_estado_response(&resp.body)?;
        #[cfg(feature = "tracing")]
        tracing::info!(
            ambiente = ?self.ambiente,
            track_id = %tid,
            estado = %estado.codigo(),
            aceptado = estado.is_aceptado(),
            rechazado = estado.is_rechazado(),
            "queried SII envelope status"
        );
        Ok(estado)
    }
}

/// Returns `true` if the last child element of the XML root is a `Signature`
/// (optionally namespace-prefixed), i.e. the envelope carries its enveloped signature.
///
/// Inner DTE signatures do not count: in an unsigned envelope the root closes right
/// after `</SetDTE>`.
pub(crate) fn has_root_signature(xml: &[u8]) -> bool {
    let Ok(text) = std::str::from_utf8(xml) else {
        return false;
    };
    let text = text.trim_end();
    let Some(root_close) = text.rfind("</") else {
        return false;
    };
    let Some(before_root) = text.get(..root_close) else {
        return false;
    };
    let before_root = before_root.trim_end();
    let Some(last_close) = before_root.rfind("</") else {
        return false;
    };
    let tag = before_root
        .get(last_close.saturating_add(2)..)
        .unwrap_or_default()
        .trim_end_matches('>')
        .trim();
    let local = tag.rsplit(':').next().unwrap_or(tag);
    local == "Signature"
}

pub(crate) fn build_multipart_upload_body(
    boundary: &str,
    rut_sender: Rut,
    rut_company: Rut,
    xml: &[u8],
) -> Vec<u8> {
    let mut out = Vec::new();
    append_form_field(
        &mut out,
        boundary,
        "rutSender",
        &rut_sender.number().to_string(),
    );
    append_form_field(&mut out, boundary, "dvSender", &rut_sender.dv().to_string());
    append_form_field(
        &mut out,
        boundary,
        "rutCompany",
        &rut_company.number().to_string(),
    );
    append_form_field(
        &mut out,
        boundary,
        "dvCompany",
        &rut_company.dv().to_string(),
    );

    out.extend_from_slice(format!("--{boundary}\r\n").as_bytes());
    out.extend_from_slice(
        b"Content-Disposition: form-data; name=\"archivo\"; filename=\"envio.xml\"\r\n",
    );
    out.extend_from_slice(b"Content-Type: text/xml\r\n\r\n");
    out.extend_from_slice(xml);
    out.extend_from_slice(b"\r\n");
    out.extend_from_slice(format!("--{boundary}--\r\n").as_bytes());
    out
}

fn append_form_field(out: &mut Vec<u8>, boundary: &str, name: &str, value: &str) {
    out.extend_from_slice(format!("--{boundary}\r\n").as_bytes());
    out.extend_from_slice(
        format!("Content-Disposition: form-data; name=\"{name}\"\r\n\r\n").as_bytes(),
    );
    out.extend_from_slice(value.as_bytes());
    out.extend_from_slice(b"\r\n");
}

fn build_soap_query_est_up(
    endpoint_url: &str,
    rut_company: Rut,
    track_id: &TrackId,
    token: &Token,
) -> String {
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\
<SOAP-ENV:Envelope xmlns:SOAP-ENV=\"http://schemas.xmlsoap.org/soap/envelope/\" \
xmlns:xsi=\"http://www.w3.org/2001/XMLSchema-instance\" \
xmlns:xsd=\"http://www.w3.org/2001/XMLSchema\">\
<SOAP-ENV:Body>\
<m:getEstUp xmlns:m=\"{endpoint_url}\">\
<Rut xsi:type=\"xsd:string\">{rut}</Rut>\
<Dv xsi:type=\"xsd:string\">{dv}</Dv>\
<TrackId xsi:type=\"xsd:string\">{track_id}</TrackId>\
<Token xsi:type=\"xsd:string\">{token}</Token>\
</m:getEstUp>\
</SOAP-ENV:Body>\
</SOAP-ENV:Envelope>",
        rut = rut_company.number(),
        dv = rut_company.dv(),
        track_id = track_id.as_str(),
        token = token.as_str()
    )
}

fn parse_upload_response(xml: &[u8]) -> Result<ResultadoUpload> {
    let mut reader = Reader::from_reader(xml);
    reader.config_mut().trim_text(true);

    let mut status = String::new();
    let mut track_id = String::new();
    let mut detail = String::new();

    let mut current_tag = Vec::new();
    let mut buf = Vec::new();

    loop {
        buf.clear();
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(ref e)) => {
                current_tag = e.name().local_name().as_ref().to_ascii_uppercase();
            }
            Ok(Event::Text(ref t)) => {
                let txt = t.unescape().map_err(|e| Error::Xml(e.to_string()))?;
                let trimmed = txt.trim();
                if !trimmed.is_empty() {
                    match current_tag.as_slice() {
                        b"STATUS" => status = trimmed.to_string(),
                        b"TRACKID" => track_id = trimmed.to_string(),
                        b"DETAIL" | b"ERROR" | b"GLOSA" if detail.is_empty() => {
                            detail = trimmed.to_string();
                        }
                        _ => {}
                    }
                }
            }
            Ok(Event::End(_)) => current_tag.clear(),
            Ok(Event::Eof) => break,
            Err(e) => return Err(Error::Xml(format!("invalid upload response XML: {e}"))),
            _ => {}
        }
    }

    if status.is_empty() {
        return Err(Error::Xml(
            "missing <STATUS> tag in SII upload response".to_string(),
        ));
    }

    if status == "0" || status == "00" {
        if !track_id.is_empty() {
            return Ok(ResultadoUpload::Recibido(TrackId::new(track_id)));
        }
        return Err(Error::Xml(
            "SII upload returned status 0 but no TRACKID found".to_string(),
        ));
    }

    Ok(ResultadoUpload::Rechazado(RechazoUpload {
        status,
        glosa: detail,
    }))
}

fn parse_estado_response(xml: &[u8]) -> Result<EstadoEnvio> {
    let raw_text = std::str::from_utf8(xml).map_err(|e| Error::Xml(e.to_string()))?;
    let inner_xml = extract_inner_soap_return(raw_text).unwrap_or_else(|| raw_text.to_string());

    let mut reader = Reader::from_reader(inner_xml.as_bytes());
    reader.config_mut().trim_text(true);

    let mut estado = String::new();
    let mut glosa = String::new();
    let mut track_id = None;
    let mut tipo_docto = None;
    let mut informados = None;
    let mut aceptados = None;
    let mut rechazados = None;
    let mut reparos = None;
    let mut num_atencion = None;

    let mut current_tag = Vec::new();
    let mut buf = Vec::new();

    loop {
        buf.clear();
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(ref e)) => {
                current_tag = e.name().local_name().as_ref().to_ascii_uppercase();
            }
            Ok(Event::Text(ref t)) => {
                let txt = t.unescape().map_err(|e| Error::Xml(e.to_string()))?;
                let trimmed = txt.trim();
                if !trimmed.is_empty() {
                    match current_tag.as_slice() {
                        b"ESTADO" if estado.is_empty() => estado = trimmed.to_string(),
                        b"GLOSA" if glosa.is_empty() => glosa = trimmed.to_string(),
                        b"TRACKID" => track_id = Some(TrackId::new(trimmed)),
                        b"TIPO_DOCTO" => tipo_docto = trimmed.parse().ok(),
                        b"INFORMADOS" => informados = trimmed.parse().ok(),
                        b"ACEPTADOS" => aceptados = trimmed.parse().ok(),
                        b"RECHAZADOS" => rechazados = trimmed.parse().ok(),
                        b"REPAROS" => reparos = trimmed.parse().ok(),
                        b"NUM_ATENCION" => num_atencion = Some(trimmed.to_string()),
                        _ => {}
                    }
                }
            }
            Ok(Event::End(_)) => current_tag.clear(),
            Ok(Event::Eof) => break,
            Err(e) => return Err(Error::Xml(format!("invalid status response XML: {e}"))),
            _ => {}
        }
    }

    if estado.is_empty() {
        return Err(Error::Xml(
            "missing <ESTADO> tag in SII status response".to_string(),
        ));
    }

    let detalle = DetalleEnvio {
        track_id,
        estado: estado.clone(),
        glosa,
        tipo_docto,
        informados,
        aceptados,
        rechazados,
        reparos,
        num_atencion,
        raw_xml: Some(inner_xml),
    };

    Ok(classify_estado(&estado, detalle))
}

fn extract_inner_soap_return(raw: &str) -> Option<String> {
    let lower = raw.to_ascii_lowercase();
    let start_tag = "<getestupreturn";
    let start_idx = lower.find(start_tag)?;
    let tag_close = raw.get(start_idx..)?.find('>')?;
    let content_start = start_idx.saturating_add(tag_close).saturating_add(1);

    let end_tag = "</getestupreturn>";
    let end_idx = lower.find(end_tag)?;
    let content = raw.get(content_start..end_idx)?;

    Some(
        content
            .replace("&lt;", "<")
            .replace("&gt;", ">")
            .replace("&quot;", "\"")
            .replace("&apos;", "'")
            .replace("&amp;", "&"),
    )
}

/// Reads the state of an envelope from the code and the counters (`estado_envio.pdf` §3.3 and §3.5, FIX-14).
///
/// Only `EPR` says how the documents ended. `SOK`, `CRT` and `FOK` are steps on the way: schema, cover and
/// signature are fine, and the documents are still to be checked. A negative code is a failure of the
/// query, not of the envelope.
pub(crate) fn classify_estado(estado: &str, detalle: DetalleEnvio) -> EstadoEnvio {
    let upper = estado.to_ascii_uppercase();
    let num_rechazados = detalle.rechazados.unwrap_or(0);
    // Documents with repairs are valid, and the SII counts them apart from the accepted ones.
    let has_valid = detalle.aceptados.unwrap_or(0) > 0 || detalle.reparos.unwrap_or(0) > 0;

    if upper == "EPR" {
        if num_rechazados > 0 {
            return EstadoEnvio::Rechazado(detalle);
        }
        if has_valid {
            return EstadoEnvio::Aceptado(detalle);
        }
        return EstadoEnvio::EnProceso(detalle);
    }

    if upper == "REC"
        || upper == "PRD"
        || upper == "PDR"
        || upper == "SOK"
        || upper == "CRT"
        || upper == "FOK"
        || upper.starts_with('-')
        || upper.contains("PROCESO")
    {
        return EstadoEnvio::EnProceso(detalle);
    }

    if upper.contains("ACEPTAD") {
        return EstadoEnvio::Aceptado(detalle);
    }

    if upper == "RCT"
        || upper == "RFR"
        || upper == "RSC"
        || upper == "RCH"
        || upper.starts_with('R')
        || upper.contains("RECHAZ")
        || num_rechazados > 0
    {
        return EstadoEnvio::Rechazado(detalle);
    }

    if has_valid {
        EstadoEnvio::Aceptado(detalle)
    } else {
        EstadoEnvio::EnProceso(detalle)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_track_id_representations() {
        let tid1 = TrackId::new("12345678");
        assert_eq!(tid1.as_str(), "12345678");
        assert_eq!(tid1.as_u64(), Some(12_345_678));
        assert_eq!(format!("{tid1}"), "12345678");
        assert_eq!(format!("{tid1:?}"), "TrackId(\"12345678\")");

        let tid2 = TrackId::from(99_887_766_u64);
        assert_eq!(tid2.as_str(), "99887766");
        assert_eq!(tid2.as_u64(), Some(99_887_766));
    }

    #[test]
    fn test_parse_upload_response_ok() {
        let xml = b"<RECEPCIONDTE><STATUS>0</STATUS><TRACKID>987654</TRACKID></RECEPCIONDTE>";
        let resultado = parse_upload_response(xml).expect("parse ok");
        let track_id = resultado.track_id().expect("recibido");
        assert_eq!(track_id.as_str(), "987654");
    }

    #[test]
    fn test_parse_upload_response_rejected() {
        let xml = b"<RECEPCIONDTE><STATUS>5</STATUS><DETAIL>Token invalido o expirado</DETAIL></RECEPCIONDTE>";
        let resultado = parse_upload_response(xml).expect("rejection is a domain value");
        assert!(resultado.is_rechazado());
        assert_eq!(
            resultado.rechazo(),
            Some(&RechazoUpload {
                status: "5".to_string(),
                glosa: "Token invalido o expirado".to_string(),
            })
        );
    }

    #[test]
    fn test_parse_upload_response_missing_status_is_xml_error() {
        let err = parse_upload_response(b"<RECEPCIONDTE></RECEPCIONDTE>").expect_err("no status");
        assert!(matches!(err, Error::Xml(_)));
    }

    #[test]
    fn test_has_root_signature() {
        assert!(has_root_signature(
            b"<EnvioDTE><SetDTE/><Signature>x</Signature></EnvioDTE>\n"
        ));
        assert!(has_root_signature(
            b"<EnvioDTE><SetDTE/><ds:Signature>x</ds:Signature>\n</EnvioDTE>"
        ));
        // Inner DTE signatures inside SetDTE do not sign the envelope.
        assert!(!has_root_signature(
            b"<EnvioDTE><SetDTE><DTE><Signature>x</Signature></DTE></SetDTE></EnvioDTE>"
        ));
        assert!(!has_root_signature(b"<xml/>"));
        assert!(!has_root_signature(b""));
        assert!(!has_root_signature(&[0xff, 0xfe]));
    }

    #[test]
    fn test_parse_estado_response_soap_epr_aceptado() {
        let soap = r#"<soapenv:Envelope xmlns:soapenv="http://schemas.xmlsoap.org/soap/envelope/">
<soapenv:Body>
<ns1:getEstUpResponse xmlns:ns1="https://maullin.sii.cl/DTEWS/QueryEstUp.jws">
<getEstUpReturn xsi:type="xsd:string">&lt;?xml version="1.0"?&gt;&lt;SII:RESPUESTA xmlns:SII="http://www.sii.cl/XMLSchema"&gt;&lt;SII:RESP_HDR&gt;&lt;TRACKID&gt;53292&lt;/TRACKID&gt;&lt;ESTADO&gt;EPR&lt;/ESTADO&gt;&lt;GLOSA&gt;Envio Procesado&lt;/GLOSA&gt;&lt;/SII:RESP_HDR&gt;&lt;SII:RESP_BODY&gt;&lt;TIPO_DOCTO&gt;33&lt;/TIPO_DOCTO&gt;&lt;INFORMADOS&gt;1&lt;/INFORMADOS&gt;&lt;ACEPTADOS&gt;1&lt;/ACEPTADOS&gt;&lt;RECHAZADOS&gt;0&lt;/RECHAZADOS&gt;&lt;REPAROS&gt;0&lt;/REPAROS&gt;&lt;/SII:RESP_BODY&gt;&lt;/SII:RESPUESTA&gt;</getEstUpReturn>
</ns1:getEstUpResponse>
</soapenv:Body>
</soapenv:Envelope>"#;

        let res = parse_estado_response(soap.as_bytes()).expect("parse estado soap");
        assert!(res.is_aceptado());
        assert!(!res.is_rechazado());
        assert_eq!(res.codigo(), "EPR");
        assert_eq!(res.glosa(), "Envio Procesado");
        assert_eq!(res.detalle().track_id.as_ref().unwrap().as_str(), "53292");
        assert_eq!(res.detalle().aceptados, Some(1));
        assert_eq!(res.detalle().rechazados, Some(0));
    }

    #[test]
    fn test_parse_estado_response_soap_epr_rechazado() {
        let soap = r#"<soapenv:Envelope xmlns:soapenv="http://schemas.xmlsoap.org/soap/envelope/">
<soapenv:Body>
<ns1:getEstUpResponse xmlns:ns1="https://maullin.sii.cl/DTEWS/QueryEstUp.jws">
<getEstUpReturn xsi:type="xsd:string">&lt;?xml version="1.0"?&gt;&lt;SII:RESPUESTA xmlns:SII="http://www.sii.cl/XMLSchema"&gt;&lt;SII:RESP_HDR&gt;&lt;TRACKID&gt;53292&lt;/TRACKID&gt;&lt;ESTADO&gt;EPR&lt;/ESTADO&gt;&lt;GLOSA&gt;Envio Rechazado por Documentos&lt;/GLOSA&gt;&lt;/SII:RESP_HDR&gt;&lt;SII:RESP_BODY&gt;&lt;TIPO_DOCTO&gt;33&lt;/TIPO_DOCTO&gt;&lt;INFORMADOS&gt;1&lt;/INFORMADOS&gt;&lt;ACEPTADOS&gt;0&lt;/ACEPTADOS&gt;&lt;RECHAZADOS&gt;1&lt;/RECHAZADOS&gt;&lt;REPAROS&gt;0&lt;/REPAROS&gt;&lt;/SII:RESP_BODY&gt;&lt;/SII:RESPUESTA&gt;</getEstUpReturn>
</ns1:getEstUpResponse>
</soapenv:Body>
</soapenv:Envelope>"#;

        let res = parse_estado_response(soap.as_bytes()).expect("parse estado soap");
        assert!(res.is_rechazado());
        assert!(!res.is_aceptado());
        assert_eq!(res.codigo(), "EPR");
        assert_eq!(res.detalle().rechazados, Some(1));
    }

    #[test]
    fn test_parse_estado_response_direct_xml() {
        let xml = r#"<SII:RESPUESTA xmlns:SII="http://www.sii.cl/XMLSchema">
<SII:RESP_HDR>
<TRACKID>991122</TRACKID>
<ESTADO>REC</ESTADO>
<GLOSA>Envio Recibido</GLOSA>
</SII:RESP_HDR>
</SII:RESPUESTA>"#;

        let res = parse_estado_response(xml.as_bytes()).expect("parse direct xml");
        assert!(res.is_en_proceso());
        assert_eq!(res.codigo(), "REC");
        assert_eq!(res.glosa(), "Envio Recibido");
    }

    // --- TASK-TEST-01: status classification per `.ai-context/public-api.md` (ADR-04) ---

    /// Builds a direct (non-SOAP) status response with the given code and optional counters.
    fn estado_xml(codigo: &str, aceptados: Option<u32>, rechazados: Option<u32>) -> String {
        let acept = aceptados.map_or_else(String::new, |a| format!("<ACEPTADOS>{a}</ACEPTADOS>"));
        let rech = rechazados.map_or_else(String::new, |r| format!("<RECHAZADOS>{r}</RECHAZADOS>"));
        let body = acept + &rech;
        format!(
            "<SII:RESPUESTA xmlns:SII=\"http://www.sii.cl/XMLSchema\"><SII:RESP_HDR>\
<ESTADO>{codigo}</ESTADO><GLOSA>g</GLOSA></SII:RESP_HDR><SII:RESP_BODY>{body}</SII:RESP_BODY>\
</SII:RESPUESTA>"
        )
    }

    #[derive(Debug, PartialEq, Eq)]
    enum Clase {
        Aceptado,
        Rechazado,
        EnProceso,
    }

    fn clase(codigo: &str, aceptados: Option<u32>, rechazados: Option<u32>) -> Clase {
        let xml = estado_xml(codigo, aceptados, rechazados);
        let estado = parse_estado_response(xml.as_bytes()).expect("valid status response");
        assert_eq!(estado.codigo(), codigo);
        match (
            estado.is_aceptado(),
            estado.is_rechazado(),
            estado.is_en_proceso(),
        ) {
            (true, false, false) => Clase::Aceptado,
            (false, true, false) => Clase::Rechazado,
            (false, false, true) => Clase::EnProceso,
            other => panic!("exactly one predicate must hold for {codigo}, got {other:?}"),
        }
    }

    #[test]
    fn test_classify_epr_uses_counters() {
        // EPR: rejected documents win, then accepted documents, otherwise still processing.
        assert_eq!(clase("EPR", None, None), Clase::EnProceso);
        assert_eq!(clase("EPR", Some(0), Some(0)), Clase::EnProceso);
        assert_eq!(clase("EPR", Some(1), Some(0)), Clase::Aceptado);
        assert_eq!(clase("EPR", Some(1), None), Clase::Aceptado);
        assert_eq!(clase("EPR", Some(0), Some(1)), Clase::Rechazado);
        assert_eq!(clase("EPR", Some(3), Some(1)), Clase::Rechazado);
        assert_eq!(clase("epr", Some(2), Some(0)), Clase::Aceptado);
    }

    #[test]
    fn test_classify_en_proceso_codes_ignore_counters() {
        // Passing the schema, the cover or the signature says nothing about the documents, and a negative
        // code is an error of the query (FIX-14).
        for codigo in [
            "REC",
            "PRD",
            "PDR",
            "SOK",
            "CRT",
            "FOK",
            "-1",
            "-3",
            "-11",
            "-14",
            "EN PROCESO",
            "rec",
        ] {
            assert_eq!(clase(codigo, None, None), Clase::EnProceso, "{codigo}");
            // Partial counters while the SII is still working never finish the envelope.
            assert_eq!(
                clase(codigo, Some(1), Some(0)),
                Clase::EnProceso,
                "{codigo}"
            );
            assert_eq!(
                clase(codigo, Some(0), Some(1)),
                Clase::EnProceso,
                "{codigo}"
            );
        }
    }

    #[test]
    fn test_classify_aceptado_codes() {
        for codigo in ["ENVIO ACEPTADO", "aceptado"] {
            assert_eq!(clase(codigo, None, None), Clase::Aceptado, "{codigo}");
            assert_eq!(clase(codigo, Some(0), Some(0)), Clase::Aceptado, "{codigo}");
        }
    }

    #[test]
    fn test_classify_epr_with_only_repairs_is_accepted() {
        let xml = estado_xml("EPR", Some(0), Some(0))
            .replace("</RECHAZADOS>", "</RECHAZADOS><REPAROS>1</REPAROS>");
        let estado = parse_estado_response(xml.as_bytes()).expect("valid");
        assert!(estado.is_aceptado());
        assert_eq!(estado.detalle().reparos, Some(1));
    }

    #[test]
    fn test_classify_rechazado_codes() {
        for codigo in ["RCT", "RFR", "RSC", "RCH", "RXX", "rct", "ENVIO RECHAZADO"] {
            assert_eq!(clase(codigo, None, None), Clase::Rechazado, "{codigo}");
            // An accepted count never turns an explicit rejection into acceptance.
            assert_eq!(
                clase(codigo, Some(1), Some(0)),
                Clase::Rechazado,
                "{codigo}"
            );
        }
    }

    #[test]
    fn test_classify_unknown_code_falls_back_to_counters() {
        // A code the SDK does not know: any rejected document is a rejection (never
        // reported as accepted), accepted documents alone mean accepted, nothing means pending.
        assert_eq!(clase("XYZ", Some(0), Some(1)), Clase::Rechazado);
        assert_eq!(clase("XYZ", Some(5), Some(2)), Clase::Rechazado);
        assert_eq!(clase("XYZ", Some(1), Some(0)), Clase::Aceptado);
        assert_eq!(clase("XYZ", Some(0), Some(0)), Clase::EnProceso);
        assert_eq!(clase("XYZ", None, None), Clase::EnProceso);
    }

    #[test]
    fn test_estado_predicates_are_exclusive() {
        let d = parse_estado_response(estado_xml("SOK", None, None).as_bytes())
            .expect("valid")
            .detalle()
            .clone();
        let aceptado = EstadoEnvio::Aceptado(d.clone());
        let rechazado = EstadoEnvio::Rechazado(d.clone());
        let en_proceso = EstadoEnvio::EnProceso(d);
        assert!(!aceptado.is_en_proceso());
        assert!(!rechazado.is_en_proceso());
        assert!(en_proceso.is_en_proceso());
        assert!(!en_proceso.is_aceptado());
        assert!(!en_proceso.is_rechazado());
    }

    #[test]
    fn test_parse_estado_response_reads_every_field() {
        let xml = "<SII:RESPUESTA xmlns:SII=\"http://www.sii.cl/XMLSchema\"><SII:RESP_HDR>\
<TRACKID>4711</TRACKID><ESTADO>EPR</ESTADO><GLOSA>Envio Procesado</GLOSA>\
<NUM_ATENCION>123 ( 2026/12/11 10:00:00)</NUM_ATENCION></SII:RESP_HDR><SII:RESP_BODY>\
<TIPO_DOCTO>33</TIPO_DOCTO><INFORMADOS>4</INFORMADOS><ACEPTADOS>3</ACEPTADOS>\
<RECHAZADOS>0</RECHAZADOS><REPAROS>1</REPAROS></SII:RESP_BODY></SII:RESPUESTA>";
        let res = parse_estado_response(xml.as_bytes()).expect("valid");
        let d = res.detalle();
        assert_eq!(d.track_id, Some(TrackId::new("4711")));
        assert_eq!(d.estado, "EPR");
        assert_eq!(d.glosa, "Envio Procesado");
        assert_eq!(d.tipo_docto, Some(33));
        assert_eq!(d.informados, Some(4));
        assert_eq!(d.aceptados, Some(3));
        assert_eq!(d.rechazados, Some(0));
        assert_eq!(d.reparos, Some(1));
        assert_eq!(
            d.num_atencion.as_deref(),
            Some("123 ( 2026/12/11 10:00:00)")
        );
        assert_eq!(d.raw_xml.as_deref(), Some(xml));
        // Repairs are counted, not a separate state.
        assert!(res.is_aceptado());
    }

    #[test]
    fn test_parse_estado_response_missing_optional_fields_are_none() {
        let res = parse_estado_response(estado_xml("REC", None, None).as_bytes()).expect("valid");
        let d = res.detalle();
        assert_eq!(d.track_id, None);
        assert_eq!(d.tipo_docto, None);
        assert_eq!(d.informados, None);
        assert_eq!(d.aceptados, None);
        assert_eq!(d.rechazados, None);
        assert_eq!(d.reparos, None);
        assert_eq!(d.num_atencion, None);
    }

    #[test]
    fn test_parse_estado_response_malformed_counters_are_none() {
        let xml = "<RESPUESTA><ESTADO>EPR</ESTADO><TIPO_DOCTO>x</TIPO_DOCTO>\
<INFORMADOS>-1</INFORMADOS><ACEPTADOS>uno</ACEPTADOS><RECHAZADOS>1.5</RECHAZADOS>\
<REPAROS>?</REPAROS></RESPUESTA>";
        let res = parse_estado_response(xml.as_bytes()).expect("valid");
        let d = res.detalle();
        assert_eq!(d.tipo_docto, None);
        assert_eq!(d.informados, None);
        assert_eq!(d.aceptados, None);
        assert_eq!(d.rechazados, None);
        assert_eq!(d.reparos, None);
        assert!(res.is_en_proceso());
    }

    #[test]
    fn test_parse_estado_response_first_estado_and_glosa_win() {
        // The header ESTADO/GLOSA come first; later elements with the same name
        // (e.g. per-document detail) must not overwrite them.
        let xml = "<RESPUESTA><RESP_HDR><ESTADO>RCT</ESTADO><GLOSA>Rechazado por caratula</GLOSA>\
</RESP_HDR><RESP_BODY><ESTADO>SOK</ESTADO><GLOSA>otra</GLOSA></RESP_BODY></RESPUESTA>";
        let res = parse_estado_response(xml.as_bytes()).expect("valid");
        assert!(res.is_rechazado());
        assert_eq!(res.codigo(), "RCT");
        assert_eq!(res.glosa(), "Rechazado por caratula");
    }

    #[test]
    fn test_parse_estado_response_text_after_closing_tag_is_ignored() {
        // Text that follows a closing tag belongs to the parent, not to the closed field.
        let xml = "<RESPUESTA><ESTADO>EPR</ESTADO><ACEPTADOS>1</ACEPTADOS>\
<RECHAZADOS>0</RECHAZADOS>9<TRACKID>77</TRACKID>X</RESPUESTA>";
        let res = parse_estado_response(xml.as_bytes()).expect("valid");
        assert_eq!(res.detalle().rechazados, Some(0));
        assert_eq!(res.detalle().track_id, Some(TrackId::new("77")));
        assert!(res.is_aceptado());
    }

    #[test]
    fn test_parse_estado_response_malformed_or_truncated_is_xml_error() {
        for xml in [
            "<RESPUESTA><ESTADO>EPR</GLOSA></RESPUESTA>",
            "<RESPUESTA><ESTADO>EPR</ESTADO></OTRO>",
            "<RESPUESTA><GLOSA>sin estado</GLOSA></RESPUESTA>",
            "<RESPUESTA><ESTADO>",
            "",
        ] {
            let err = parse_estado_response(xml.as_bytes()).expect_err(xml);
            assert!(matches!(err, Error::Xml(_)), "{xml}: {err:?}");
        }
        let err = parse_estado_response(&[0xff, 0xfe]).expect_err("not UTF-8");
        assert!(matches!(err, Error::Xml(_)));
    }

    #[test]
    fn test_upload_received_is_not_rechazado() {
        let res = parse_upload_response(
            b"<RECEPCIONDTE><RUTSENDER>1</RUTSENDER><STATUS>0</STATUS><TRACKID>55</TRACKID></RECEPCIONDTE>",
        )
        .expect("valid");
        assert!(!res.is_rechazado());
        assert_eq!(res.rechazo(), None);
        assert_eq!(res, ResultadoUpload::Recibido(TrackId::new("55")));
        let res = parse_upload_response(
            b"<RECEPCIONDTE><STATUS>00</STATUS><TRACKID>56</TRACKID></RECEPCIONDTE>",
        )
        .expect("valid");
        assert_eq!(res.track_id(), Some(&TrackId::new("56")));
    }

    #[test]
    fn test_upload_status_zero_without_trackid_is_xml_error() {
        let err = parse_upload_response(b"<RECEPCIONDTE><STATUS>0</STATUS></RECEPCIONDTE>")
            .expect_err("no track id");
        assert!(matches!(err, Error::Xml(_)));
    }

    #[test]
    fn test_upload_rejection_keeps_first_detail() {
        let res = parse_upload_response(
            b"<RECEPCIONDTE><STATUS>7</STATUS><DETAIL>Primero</DETAIL><ERROR>Segundo</ERROR>\
<GLOSA>Tercero</GLOSA></RECEPCIONDTE>",
        )
        .expect("rejection is a value");
        assert_eq!(
            res.rechazo(),
            Some(&RechazoUpload {
                status: "7".to_string(),
                glosa: "Primero".to_string(),
            })
        );
        assert_eq!(res.track_id(), None);
        // ERROR alone (no DETAIL) is also used as the explanation; none at all is empty.
        let res = parse_upload_response(
            b"<RECEPCIONDTE><STATUS>1</STATUS><ERROR>Sin permiso</ERROR></RECEPCIONDTE>",
        )
        .expect("value");
        assert_eq!(res.rechazo().map(|r| r.glosa.as_str()), Some("Sin permiso"));
        let res = parse_upload_response(b"<RECEPCIONDTE><STATUS>3</STATUS></RECEPCIONDTE>")
            .expect("value");
        assert_eq!(res.rechazo().map(|r| r.glosa.as_str()), Some(""));
    }

    #[test]
    fn test_upload_text_after_closing_tag_is_ignored() {
        let res = parse_upload_response(
            b"<RECEPCIONDTE><STATUS>0</STATUS>9<TRACKID>123</TRACKID>tail</RECEPCIONDTE>",
        )
        .expect("valid");
        assert_eq!(res, ResultadoUpload::Recibido(TrackId::new("123")));
    }

    #[test]
    fn test_upload_malformed_or_truncated_is_xml_error() {
        for xml in [
            &b"<RECEPCIONDTE><STATUS>0</STATUS><TRACKID>1</OTRO></RECEPCIONDTE>"[..],
            b"<RECEPCIONDTE><STATUS>0</STATUS><TRACKID>1</TRACKID></OTRO>",
            b"<RECEPCIONDTE><STATUS>",
            b"",
        ] {
            let err = parse_upload_response(xml).expect_err("malformed");
            assert!(matches!(err, Error::Xml(_)), "{err:?}");
        }
    }

    #[test]
    fn test_track_id_as_ref_is_the_id() {
        let tid = TrackId::new("0042");
        let s: &str = tid.as_ref();
        assert_eq!(s, "0042");
        assert_eq!(TrackId::from("x1").as_ref(), "x1");
    }
}
