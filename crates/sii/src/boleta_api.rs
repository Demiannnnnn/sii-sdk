//! Client of the SII service that receives boletas in production (TASK-BOLETA-01).
//!
//! Boletas (types 39 and 41) do not travel through `DTEUpload`: the *Instructivo Técnico Boleta Electrónica* of
//! the SII gives them REST services on other servers, with their **own seed and token**, up to
//! [`MAX_BOLETAS_POR_ENVIO`] documents per envelope and a Track ID of 15 digits.
//!
//! Sources, because not all of it is confirmed:
//! - Official instructive: separate token, limit of 500, Track ID of 15 digits, status by Track ID.
//! - Published examples of the service (not official): servers, paths, form fields and the JSON of the upload.
//! - **To confirm against the `OpenAPI` document of the SII before production:** the path and the JSON of the
//!   status query (`estadistica`, `detalle_rep_rech`). The parser accepts missing fields for that reason.
//!
//! In certification, integrators report that boletas are still received by `DTEUpload`
//! ([`crate::SiiClient::enviar_boleta`]); this client also has the certification servers.

use crate::auth::{Semilla, SolicitudToken, Token};
use crate::client::{
    DetalleEnvio, EstadoEnvio, RechazoUpload, ResultadoUpload, TrackId, build_multipart_upload_body,
    classify_estado, has_root_signature,
};
use crate::codes::Ambiente;
use crate::envio::EnvioBoleta;
use crate::error::{Error, Result};
use crate::signature::{Certificate, Signer};
use crate::transport::{Request, Response, Transport};
use crate::types::Rut;
use crate::xml_doc::{decode, to_declared_encoding};
use serde_json::Value;
use std::fmt;

pub use crate::envio::MAX_BOLETAS_POR_ENVIO;

const SEED_PATH: &str = "/recursos/v1/boleta.electronica.semilla";
const TOKEN_PATH: &str = "/recursos/v1/boleta.electronica.token";
const UPLOAD_PATH: &str = "/recursos/v1/boleta.electronica.envio";

/// The service refuses clients without an agent of this form.
const USER_AGENT: &str = "Mozilla/4.0 (compatible; PROG 1.0; Windows NT)";

/// Longest text of an unexpected answer kept in a message.
const MAX_GLOSA: usize = 300;

/// Session token of the boleta service.
///
/// A type of its own: the token of invoices is refused by this service, and this one by theirs.
#[derive(Clone, PartialEq, Eq)]
pub struct TokenBoleta(Token);

impl TokenBoleta {
    /// Wraps a token obtained before from the boleta service.
    #[must_use]
    pub fn new(valor: impl Into<String>) -> Self {
        Self(Token::new(valor))
    }

    /// Returns the token text, to keep it between calls.
    #[inline]
    #[must_use]
    pub fn as_str(&self) -> &str {
        self.0.as_str()
    }
}

impl fmt::Debug for TokenBoleta {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("TokenBoleta").field(&"[REDACTED]").finish()
    }
}

/// A boleta the SII rejected or accepted with repairs, as listed in the status of its envelope.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BoletaObservada {
    /// Document type (39 or 41), if the SII gives it.
    pub tipo: Option<u16>,
    /// Folio, if the SII gives it.
    pub folio: Option<u64>,
    /// State of the document in the words of the SII.
    pub estado: String,
    /// Explanation of the document.
    pub descripcion: String,
    /// Each error or repair, one per line of the SII.
    pub errores: Vec<String>,
}

/// Status of an envelope of boletas.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EstadoEnvioBoleta {
    /// Same classification as an envelope of invoices. The counters add every document type.
    pub estado: EstadoEnvio,
    /// Boletas with errors or repairs. The other ones are not listed by the SII.
    pub observadas: Vec<BoletaObservada>,
}

/// Client of the REST services for boletas.
pub struct BoletaClient<T: Transport> {
    ambiente: Ambiente,
    transport: T,
}

impl<T: Transport> BoletaClient<T> {
    /// Creates a client for `ambiente` over `transport`.
    pub const fn new(ambiente: Ambiente, transport: T) -> Self {
        Self {
            ambiente,
            transport,
        }
    }

    /// Server of the seed, the token and the queries.
    const fn api_url(&self) -> &'static str {
        match self.ambiente {
            Ambiente::Certificacion => "https://apicert.sii.cl",
            Ambiente::Produccion => "https://api.sii.cl",
        }
    }

    /// Server that receives the envelopes.
    const fn upload_url(&self) -> &'static str {
        match self.ambiente {
            Ambiente::Certificacion => "https://pangal.sii.cl",
            Ambiente::Produccion => "https://rahue.sii.cl",
        }
    }

    /// Gets a seed of the boleta service.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Transport`] if the request fails and [`Error::Auth`] if the SII gives no seed.
    pub fn obtener_semilla(&self) -> Result<Semilla> {
        let req = Request::get(format!("{}{SEED_PATH}", self.api_url()))
            .with_header("Accept", "application/xml")
            .with_header("User-Agent", USER_AGENT);
        let resp = self.transport.send(&req)?;
        require_success(&resp, "seed")?;
        Semilla::parse_xml(&resp.body)
    }

    /// Exchanges a signed seed for a token of the boleta service.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Transport`] if the request fails and [`Error::Auth`] if the SII gives no token.
    pub fn obtener_token_con_solicitud(&self, solicitud: &SolicitudToken) -> Result<TokenBoleta> {
        let req = Request::post(
            format!("{}{TOKEN_PATH}", self.api_url()),
            solicitud.as_bytes().to_vec(),
        )
        .with_header("Accept", "application/xml")
        .with_header("Content-Type", "application/xml")
        .with_header("User-Agent", USER_AGENT);
        let resp = self.transport.send(&req)?;
        require_success(&resp, "token")?;
        Token::parse_xml(&resp.body).map(TokenBoleta)
    }

    /// Seed, signature and token in one step.
    ///
    /// # Errors
    ///
    /// Returns [`Error`] if the seed, its signature or the exchange fails.
    pub fn obtener_token(
        &self,
        signer: &dyn Signer,
        cert: &dyn Certificate,
    ) -> Result<TokenBoleta> {
        let semilla = self.obtener_semilla()?;
        let solicitud = semilla.firmar(signer, cert)?;
        self.obtener_token_con_solicitud(&solicitud)
    }

    /// Uploads a signed envelope of boletas.
    ///
    /// # Errors
    ///
    /// Returns [`Error::EnvioSinFirma`] (without sending anything) if the signed XML is missing or lacks the
    /// signature of the envelope, [`Error::Auth`] if the token is refused, and [`Error::Transport`] if the
    /// service fails or its answer cannot be read. After a transport error the envelope **may have been
    /// received**: look for it before sending it again. A rejection is `Ok(`[`ResultadoUpload::Rechazado`]`)`.
    pub fn enviar(&self, envio: &EnvioBoleta, token: &TokenBoleta) -> Result<ResultadoUpload> {
        let xml = envio.signed_xml().ok_or(Error::EnvioSinFirma)?;
        self.enviar_raw(*envio.rut_envia(), *envio.rut_emisor(), xml, token)
    }

    /// Uploads the XML of a signed `EnvioBOLETA`.
    ///
    /// # Errors
    ///
    /// Same as [`BoletaClient::enviar`].
    pub fn enviar_raw(
        &self,
        rut_sender: Rut,
        rut_company: Rut,
        xml: &[u8],
        token: &TokenBoleta,
    ) -> Result<ResultadoUpload> {
        if !has_root_signature(decode(xml)?.as_bytes()) {
            return Err(Error::EnvioSinFirma);
        }
        let boundary = "---------------------------sii_sdk_boundary_2026";
        let body = build_multipart_upload_body(
            boundary,
            rut_sender,
            rut_company,
            &to_declared_encoding(xml),
        );
        let req = Request::post(format!("{}{UPLOAD_PATH}", self.upload_url()), body)
            .with_header(
                "Content-Type",
                format!("multipart/form-data; boundary={boundary}"),
            )
            .with_header("Accept", "application/json")
            .with_header("Cookie", format!("TOKEN={}", token.as_str()))
            .with_header("User-Agent", USER_AGENT);
        let resp = self.transport.send(&req)?;
        let resultado = parse_upload(&resp)?;
        #[cfg(feature = "tracing")]
        tracing::info!(
            ambiente = ?self.ambiente,
            rut_emisor = %rut_company,
            rechazado = resultado.is_rechazado(),
            "uploaded boleta envelope to SII"
        );
        Ok(resultado)
    }

    /// Asks for the status of an envelope.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Transport`] if `track_id` is not a number, the service fails or its answer cannot be
    /// read, and [`Error::Auth`] if the token is refused.
    pub fn estado(
        &self,
        rut_emisor: Rut,
        track_id: impl Into<TrackId>,
        token: &TokenBoleta,
    ) -> Result<EstadoEnvioBoleta> {
        let track_id = track_id.into();
        // It is part of the path: only digits, so that no other resource can be asked for.
        if track_id.as_u64().is_none() {
            return Err(Error::Transport("the Track ID must be a number".into()));
        }
        let url = format!(
            "{}{UPLOAD_PATH}/{}-{}-{track_id}",
            self.api_url(),
            rut_emisor.number(),
            rut_emisor.dv(),
        );
        let req = Request::get(url)
            .with_header("Accept", "application/json")
            .with_header("Cookie", format!("TOKEN={}", token.as_str()))
            .with_header("User-Agent", USER_AGENT);
        let resp = self.transport.send(&req)?;
        require_success(&resp, "status")?;
        parse_estado(&resp.body, track_id)
    }
}

/// `401` and `403` are the token; any other answer that is not a success is a failure of the service.
fn require_success(resp: &Response, service: &str) -> Result<()> {
    match resp.status {
        200..=299 => Ok(()),
        401 | 403 => Err(Error::Auth(format!(
            "the SII refused the boleta token (HTTP {})",
            resp.status
        ))),
        status => Err(Error::Transport(format!(
            "the SII boleta {service} service answered HTTP {status}"
        ))),
    }
}

fn parse_json(body: &[u8]) -> Result<Value> {
    serde_json::from_slice(body)
        .map_err(|e| Error::Transport(format!("the SII boleta service did not answer JSON: {e}")))
}

/// Text of a field that the SII may write as text or as a number.
fn text(value: &Value, key: &str) -> Option<String> {
    let text = match value.get(key)? {
        Value::String(s) => s.trim().to_string(),
        Value::Number(n) => n.to_string(),
        _ => return None,
    };
    (!text.is_empty()).then_some(text)
}

fn number(value: &Value, key: &str) -> Option<u64> {
    text(value, key)?.parse().ok()
}

fn items<'a>(value: &'a Value, key: &str) -> &'a [Value] {
    value
        .get(key)
        .and_then(Value::as_array)
        .map_or(&[], Vec::as_slice)
}

fn shorten(text: &str) -> String {
    text.trim().chars().take(MAX_GLOSA).collect()
}

fn parse_upload(resp: &Response) -> Result<ResultadoUpload> {
    // A `400` is about the envelope: it was not received and sending it again will not help.
    if resp.status == 400 {
        let raw = String::from_utf8_lossy(&resp.body);
        let json = serde_json::from_slice::<Value>(&resp.body).unwrap_or(Value::Null);
        return Ok(ResultadoUpload::Rechazado(RechazoUpload {
            status: text(&json, "estado").unwrap_or_else(|| "400".to_string()),
            glosa: text(&json, "descripcion").map_or_else(|| shorten(&raw), |d| shorten(&d)),
        }));
    }
    require_success(resp, "upload")?;
    let json = parse_json(&resp.body)?;
    if let Some(track_id) = text(&json, "trackid").filter(|id| id != "0") {
        return Ok(ResultadoUpload::Recibido(TrackId::new(track_id)));
    }
    let status = text(&json, "estado").ok_or_else(|| {
        Error::Transport("the SII answered the upload without a Track ID nor a state".into())
    })?;
    Ok(ResultadoUpload::Rechazado(RechazoUpload {
        status,
        glosa: text(&json, "descripcion").map_or_else(String::new, |d| shorten(&d)),
    }))
}

fn parse_estado(body: &[u8], asked: TrackId) -> Result<EstadoEnvioBoleta> {
    let json = parse_json(body)?;
    let estado = text(&json, "estado").ok_or_else(|| {
        Error::Transport("the SII answered the status of the envelope without a state".into())
    })?;

    let stats = items(&json, "estadistica");
    let total = |key: &str| -> Option<u32> {
        let counts: Vec<u64> = stats.iter().filter_map(|s| number(s, key)).collect();
        if counts.is_empty() {
            return None;
        }
        let sum = counts.iter().fold(0_u64, |acc, n| acc.saturating_add(*n));
        u32::try_from(sum).ok()
    };
    let tipo_docto = match stats {
        [only] => number(only, "tipo").and_then(|t| u16::try_from(t).ok()),
        _ => None,
    };

    let detalle = DetalleEnvio {
        track_id: Some(text(&json, "trackid").map_or(asked, TrackId::new)),
        estado: estado.clone(),
        glosa: text(&json, "descripcion").unwrap_or_default(),
        tipo_docto,
        informados: total("informados"),
        aceptados: total("aceptados"),
        rechazados: total("rechazados"),
        reparos: total("reparos"),
        num_atencion: None,
        raw_xml: Some(String::from_utf8_lossy(body).into_owned()),
    };

    Ok(EstadoEnvioBoleta {
        estado: classify_estado(&estado, detalle),
        observadas: items(&json, "detalle_rep_rech")
            .iter()
            .map(parse_observada)
            .collect(),
    })
}

fn parse_observada(value: &Value) -> BoletaObservada {
    let errores = items(value, "error")
        .iter()
        .filter_map(|e| {
            let parts: Vec<String> = ["codigo", "descripcion", "detalle"]
                .iter()
                .filter_map(|key| text(e, key))
                .collect();
            (!parts.is_empty()).then(|| shorten(&parts.join(" - ")))
        })
        .collect();
    BoletaObservada {
        tipo: number(value, "tipo").and_then(|t| u16::try_from(t).ok()),
        folio: number(value, "folio"),
        estado: text(value, "estado").unwrap_or_default(),
        descripcion: text(value, "descripcion").unwrap_or_default(),
        errores,
    }
}
