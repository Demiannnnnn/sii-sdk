//! Client of the SII service for boletas (TASK-BOLETA-01), without network.

use sii::transport::Method;
use sii::types::Rut;
use sii::{
    Ambiente, BoletaClient, EnvioBoleta, Error, MAX_BOLETAS_POR_ENVIO, MemoryTransport, Response,
    ResultadoUpload, TipoDte, TokenBoleta,
};

type TestResult = std::result::Result<(), Box<dyn std::error::Error>>;

const ENVIO: &[u8] = b"<?xml version=\"1.0\" encoding=\"ISO-8859-1\"?><EnvioBOLETA><SetDTE ID=\"SetDoc\"></SetDTE><Signature>x</Signature></EnvioBOLETA>";
const UPLOAD_CERT: &str = "https://pangal.sii.cl/recursos/v1/boleta.electronica.envio";
const TRACK_ID: &str = "123456789012345";

fn emisor() -> Result<Rut, Error> {
    Rut::parse("76.086.428-5")
}

fn token() -> TokenBoleta {
    TokenBoleta::new("BOLETA_TOKEN")
}

fn json(status: u16, body: &str) -> Response {
    Response::new(status, body.as_bytes().to_vec()).with_header("Content-Type", "application/json")
}

fn envio(signed: bool) -> Result<EnvioBoleta, Error> {
    let date = sii::dte::parse_date("2026-01-15")?;
    let envio = EnvioBoleta::nuevo(emisor()?, emisor()?, date, 0);
    if signed {
        Ok(envio.with_signed_xml(ENVIO.to_vec()))
    } else {
        Ok(envio)
    }
}

fn upload(response: Response) -> sii::Result<ResultadoUpload> {
    let transport = MemoryTransport::new();
    transport.register_exact(UPLOAD_CERT, response);
    BoletaClient::new(Ambiente::Certificacion, &transport).enviar(&envio(true)?, &token())
}

fn estado(body: &str) -> sii::Result<sii::EstadoEnvioBoleta> {
    let transport = MemoryTransport::new();
    transport.register_exact(
        format!(
            "https://apicert.sii.cl/recursos/v1/boleta.electronica.envio/76086428-5-{TRACK_ID}"
        ),
        json(200, body),
    );
    BoletaClient::new(Ambiente::Certificacion, &transport).estado(emisor()?, TRACK_ID, &token())
}

#[test]
fn uploads_to_the_boleta_server_with_its_own_token() -> TestResult {
    let transport = MemoryTransport::new();
    transport.register_exact(
        UPLOAD_CERT,
        json(
            200,
            r#"{"rut_emisor":"76086428-5","rut_envia":"76086428-5","trackid":123456789012345,"fecha_recepcion":"2026-01-15 12:00:00","estado":"REC","file":"envio.xml"}"#,
        ),
    );
    let client = BoletaClient::new(Ambiente::Certificacion, &transport);
    let resultado = client.enviar(&envio(true)?, &token())?;
    assert_eq!(
        resultado.track_id().map(sii::TrackId::as_str),
        Some(TRACK_ID)
    );

    let requests = transport.requests();
    let request = &requests[0];
    assert_eq!(request.method, Method::Post);
    assert_eq!(request.header("Cookie"), Some("TOKEN=BOLETA_TOKEN"));
    let body = String::from_utf8_lossy(&request.body);
    for field in [
        "rutSender",
        "dvSender",
        "rutCompany",
        "dvCompany",
        "archivo",
    ] {
        assert!(
            body.contains(&format!("name=\"{field}\"")),
            "missing {field}"
        );
    }
    Ok(())
}

#[test]
fn production_uses_its_own_servers() -> TestResult {
    let transport = MemoryTransport::new();
    transport.register_exact(
        "https://rahue.sii.cl/recursos/v1/boleta.electronica.envio",
        json(200, r#"{"trackid":"1014","estado":"REC"}"#),
    );
    transport.register_prefix(
        "https://api.sii.cl/recursos/v1/boleta.electronica.envio/",
        json(200, r#"{"trackid":"1014","estado":"REC"}"#),
    );
    let client = BoletaClient::new(Ambiente::Produccion, &transport);
    assert!(client.enviar(&envio(true)?, &token())?.track_id().is_some());
    assert!(
        client
            .estado(emisor()?, "1014", &token())?
            .estado
            .is_en_proceso()
    );
    Ok(())
}

#[test]
fn an_unsigned_envelope_is_never_sent() -> TestResult {
    let transport = MemoryTransport::new();
    let client = BoletaClient::new(Ambiente::Certificacion, &transport);
    assert!(matches!(
        client.enviar(&envio(false)?, &token()),
        Err(Error::EnvioSinFirma)
    ));
    assert_eq!(transport.requests(), [] as [sii::Request; 0]);
    Ok(())
}

#[test]
fn reads_each_answer_of_the_upload() -> TestResult {
    let rejected = upload(json(
        400,
        r#"{"estado":"RSC","descripcion":"Error de esquema"}"#,
    ))?;
    let rechazo = rejected.rechazo().ok_or("must be a rejection")?;
    assert_eq!(
        (rechazo.status.as_str(), rechazo.glosa.as_str()),
        ("RSC", "Error de esquema")
    );

    let plain = upload(Response::new(400, b"archivo no valido".to_vec()))?;
    assert_eq!(
        plain.rechazo().map(|r| r.glosa.as_str()),
        Some("archivo no valido")
    );

    assert!(matches!(
        upload(json(401, "NO ESTA AUTENTICADO")),
        Err(Error::Auth(_))
    ));
    assert!(matches!(upload(json(503, "")), Err(Error::Transport(_))));
    assert!(matches!(
        upload(json(200, "<html>")),
        Err(Error::Transport(_))
    ));
    // Without a Track ID nor a state nobody knows whether it was received: never a rejection.
    assert!(matches!(upload(json(200, "{}")), Err(Error::Transport(_))));
    Ok(())
}

#[test]
fn adds_the_counters_of_every_type_and_accepts_only_a_finished_envelope() -> TestResult {
    let status = estado(
        r#"{"trackid":123456789012345,"estado":"EPR","estadistica":[
            {"tipo":39,"informados":2,"aceptados":1,"rechazados":0,"reparos":1},
            {"tipo":41,"informados":1,"aceptados":1,"rechazados":0,"reparos":0}]}"#,
    )?;
    assert!(status.estado.is_aceptado());
    let detalle = status.estado.detalle();
    assert_eq!(
        (
            detalle.informados,
            detalle.aceptados,
            detalle.reparos,
            detalle.tipo_docto
        ),
        (Some(3), Some(2), Some(1), None)
    );

    for waiting in ["REC", "SOK", "FOK", "PRD"] {
        let status = estado(&format!(r#"{{"estado":"{waiting}"}}"#))?;
        assert!(status.estado.is_en_proceso(), "{waiting}");
    }
    assert!(estado(r#"{"estado":"RSC"}"#)?.estado.is_rechazado());
    assert!(matches!(estado("{}"), Err(Error::Transport(_))));
    Ok(())
}

#[test]
fn lists_the_boletas_with_errors() -> TestResult {
    let status = estado(
        r#"{"estado":"EPR","estadistica":[{"tipo":39,"informados":2,"aceptados":1,"rechazados":1,"reparos":0}],
            "detalle_rep_rech":[{"tipo":39,"folio":1024,"estado":"RCH","descripcion":"DTE Rechazado",
              "error":[{"seccion":"CAF","codigo":505,"descripcion":"Firma DTE Incorrecta","detalle":"x"}]}]}"#,
    )?;
    assert!(status.estado.is_rechazado());
    let observed = &status.observadas[0];
    assert_eq!((observed.tipo, observed.folio), (Some(39), Some(1024)));
    assert_eq!(observed.errores, ["505 - Firma DTE Incorrecta - x"]);
    Ok(())
}

#[test]
fn a_track_id_that_is_not_a_number_is_refused_before_asking() -> TestResult {
    let transport = MemoryTransport::new();
    let client = BoletaClient::new(Ambiente::Certificacion, &transport);
    assert!(client.estado(emisor()?, "../token", &token()).is_err());
    assert_eq!(transport.requests(), [] as [sii::Request; 0]);
    Ok(())
}

#[test]
fn the_token_never_shows_in_debug() {
    assert!(!format!("{:?}", token()).contains("BOLETA_TOKEN"));
}

#[test]
fn an_envelope_holds_500_boletas_at_most() -> TestResult {
    let mut envio = envio(false)?;
    for _ in 0..MAX_BOLETAS_POR_ENVIO {
        envio.agregar(TipoDte::Boleta, b"<DTE/>")?;
    }
    assert!(matches!(
        envio.agregar(TipoDte::Boleta, b"<DTE/>"),
        Err(Error::DteValidation(_))
    ));
    assert_eq!(envio.len(), MAX_BOLETAS_POR_ENVIO);
    Ok(())
}
