//! Integration tests verifying that the optional `tracing` feature emits high-level
//! operational events while strictly omitting cryptographic secrets, session tokens,
//! full signed XML payloads, and sensitive receiver personal data (SEC-02).

#![cfg(feature = "tracing")]

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD as BASE64_STANDARD;
use rsa::pkcs1::{EncodeRsaPrivateKey, EncodeRsaPublicKey, LineEnding};
use rsa::pkcs1v15::SigningKey;
use rsa::rand_core::OsRng;
use rsa::signature::{SignatureEncoding as _, Signer as _};
use rsa::traits::PublicKeyParts as _;
use rsa::{RsaPrivateKey, RsaPublicKey};
use sha1::Sha1;
use sii::auth::SolicitudToken;
use sii::caf::Caf;
use sii::client::{EstadoEnvio, ResultadoUpload, SiiClient};
use sii::codes::Ambiente;
use sii::dte::{Detalle, Emisor, FacturaAfectaBuilder, Receptor};
use sii::signature::{Certificate, Signer, sign_dte, verify};
use sii::ted::{Dd, Ted};
use sii::transport::{MemoryTransport, Response};
use sii::types::{Monto, Rut};
use std::collections::VecDeque;
use std::fmt::Write as _;
use std::sync::{Arc, Mutex};
use tracing::field::{Field, Visit};
use tracing::span::{Attributes, Id, Record};
use tracing::{Event, Metadata, Subscriber};

#[derive(Default)]
struct FieldRecorder {
    rendered: String,
}

impl Visit for FieldRecorder {
    fn record_debug(&mut self, field: &Field, value: &dyn std::fmt::Debug) {
        let _ = write!(self.rendered, "{}={value:?} ", field.name());
    }

    fn record_str(&mut self, field: &Field, value: &str) {
        let _ = write!(self.rendered, "{}={value} ", field.name());
    }

    fn record_u64(&mut self, field: &Field, value: u64) {
        let _ = write!(self.rendered, "{}={value} ", field.name());
    }

    fn record_i64(&mut self, field: &Field, value: i64) {
        let _ = write!(self.rendered, "{}={value} ", field.name());
    }

    fn record_bool(&mut self, field: &Field, value: bool) {
        let _ = write!(self.rendered, "{}={value} ", field.name());
    }
}

#[derive(Clone, Default)]
struct RecordingSubscriber {
    events: Arc<Mutex<Vec<String>>>,
}

impl RecordingSubscriber {
    fn snapshot(&self) -> Vec<String> {
        self.events
            .lock()
            .map(|guard| guard.clone())
            .unwrap_or_default()
    }
}

impl Subscriber for RecordingSubscriber {
    fn enabled(&self, _metadata: &Metadata<'_>) -> bool {
        true
    }

    fn new_span(&self, _span: &Attributes<'_>) -> Id {
        Id::from_u64(1)
    }

    fn record(&self, _span: &Id, _values: &Record<'_>) {}

    fn record_follows_from(&self, _span: &Id, _follows: &Id) {}

    fn event(&self, event: &Event<'_>) {
        let mut recorder = FieldRecorder::default();
        event.record(&mut recorder);
        if let Ok(mut guard) = self.events.lock() {
            guard.push(recorder.rendered);
        }
    }

    fn enter(&self, _span: &Id) {}

    fn exit(&self, _span: &Id) {}
}

struct ToySigner {
    private_key: RsaPrivateKey,
}

impl Signer for ToySigner {
    fn sign(&self, data: &[u8]) -> sii::error::Result<Vec<u8>> {
        let key = SigningKey::<Sha1>::new(self.private_key.clone());
        Ok(key.sign(data).to_vec())
    }
}

struct ToyCert {
    public_key: RsaPublicKey,
}

impl Certificate for ToyCert {
    fn raw_der(&self) -> &[u8] {
        b"TOY-CERT-DER-BYTES-NOT-A-REAL-CERT"
    }

    fn public_key(&self) -> sii::error::Result<RsaPublicKey> {
        Ok(self.public_key.clone())
    }
}

fn build_synthetic_caf_xml(
    caf_priv: &RsaPrivateKey,
    sii_priv: &RsaPrivateKey,
) -> Result<(Vec<u8>, String), String> {
    let caf_pub = RsaPublicKey::from(caf_priv);
    let m_b64 = BASE64_STANDARD.encode(caf_pub.n().to_bytes_be());
    let e_b64 = BASE64_STANDARD.encode(caf_pub.e().to_bytes_be());

    let rsask_pem = caf_priv
        .to_pkcs1_pem(LineEnding::LF)
        .map_err(|e| e.to_string())?
        .as_str()
        .to_owned();
    let rsapubk_pem = caf_pub
        .to_pkcs1_pem(LineEnding::LF)
        .map_err(|e| e.to_string())?;

    let da_xml = format!(
        "<DA><RE>76086428-5</RE><RS>EMPRESA DE PRUEBA SPA</RS><TD>33</TD><RNG><D>1</D><H>100</H></RNG><FA>2026-01-01</FA><RSAPK><M>{m_b64}</M><E>{e_b64}</E></RSAPK><IDK>100</IDK></DA>"
    );
    let sii_signer = SigningKey::<Sha1>::new(sii_priv.clone());
    let frma_b64 = BASE64_STANDARD.encode(sii_signer.sign(da_xml.as_bytes()).to_bytes());

    let xml = format!(
        "<?xml version=\"1.0\" encoding=\"ISO-8859-1\"?>\n<AUTORIZACION>\n<CAF version=\"1.0\">\n{da_xml}\n<FRMA algoritmo=\"SHA1withRSA\">{frma_b64}</FRMA>\n</CAF>\n<RSASK>\n{rsask_pem}\n</RSASK>\n<RSAPUBK>\n{rsapubk_pem}\n</RSAPUBK>\n</AUTORIZACION>"
    );
    Ok((xml.into_bytes(), rsask_pem))
}

#[test]
fn tracing_caf_ted_and_signature_redact_secrets() {
    let mut rng = OsRng;
    let caf_priv = RsaPrivateKey::new(&mut rng, 1024).expect("caf keygen");
    let sii_priv = RsaPrivateKey::new(&mut rng, 1024).expect("sii keygen");
    let sii_pub = RsaPublicKey::from(&sii_priv);
    let emitter_priv = RsaPrivateKey::new(&mut rng, 1024).expect("emitter keygen");
    let emitter_pub = RsaPublicKey::from(&emitter_priv);

    let (caf_xml, rsask_pem) = build_synthetic_caf_xml(&caf_priv, &sii_priv).expect("caf xml");
    let key_fragment = rsask_pem
        .lines()
        .nth(1)
        .expect("private key base64 line")
        .to_owned();

    let receiver_name = "RECEPTOR PRIVADO SECRETO SA";
    let receiver_addr = "CALLE CONFIDENCIAL 999";
    let subscriber = RecordingSubscriber::default();

    tracing::subscriber::with_default(subscriber.clone(), || {
        let caf = Caf::parse_and_verify(&caf_xml, &sii_pub).expect("parse and verify caf");

        let emisor_rut = Rut::parse("76086428-5").expect("emisor rut");
        let receptor_rut = Rut::parse("77777777-7").expect("receptor rut");
        let dte = FacturaAfectaBuilder::new()
            .folio(42)
            .fch_emis(time::Date::from_calendar_date(2026, time::Month::December, 8).expect("date"))
            .emisor(Emisor {
                rut_emisor: emisor_rut,
                rzn_soc: "EMPRESA DE PRUEBA SPA".into(),
                giro_emis: "SERVICIOS".into(),
                acteco: vec![620_100],
                cdg_sii_sucur: None,
                dir_origen: "AV CENTRAL 1".into(),
                cmna_origen: "SANTIAGO".into(),
                ciudad_origen: Some("SANTIAGO".into()),
            })
            .receptor(Receptor {
                rut_recep: receptor_rut,
                rzn_soc_recep: receiver_name.into(),
                giro_recep: Some("GIRO CONFIDENCIAL".into()),
                dir_recep: Some(receiver_addr.into()),
                cmna_recep: Some("PROVIDENCIA".into()),
                ciudad_recep: Some("SANTIAGO".into()),
            })
            .item(Detalle::new(
                1,
                "ITEM CONFIDENCIAL",
                Monto::from_pesos(10_000),
            ))
            .build()
            .expect("build dte");

        let timestamp = time::OffsetDateTime::from_unix_timestamp(1_765_000_000).expect("ts");
        let dd = Dd::from_dte(&dte, &caf, 42, &timestamp).expect("dd");
        let _ted = Ted::new(dd, &caf).expect("ted");

        let dte_xml = dte.to_xml().expect("dte xml");
        let signer = ToySigner {
            private_key: emitter_priv,
        };
        let cert = ToyCert {
            public_key: emitter_pub,
        };
        let signed_dte = sign_dte(&dte_xml, &signer, &cert).expect("sign dte");
        assert!(verify(&signed_dte).expect("verify dte"));
    });

    let joined = subscriber.snapshot().join("\n");
    assert!(joined.contains("parsed CAF"), "missing CAF event: {joined}");
    assert!(
        joined.contains("verified CAF FRMA signature"),
        "missing FRMA event: {joined}"
    );
    assert!(
        joined.contains("generated TED stamp") && joined.contains("folio=42"),
        "missing TED event: {joined}"
    );
    assert!(
        joined.contains("signed XML element"),
        "missing XMLDSig sign event: {joined}"
    );
    assert!(
        joined.contains("verified XMLDSig signature"),
        "missing XMLDSig verify event: {joined}"
    );

    let forbidden = [
        "BEGIN RSA PRIVATE KEY",
        "BEGIN PRIVATE KEY",
        key_fragment.as_str(),
        receiver_name,
        receiver_addr,
        "GIRO CONFIDENCIAL",
        "ITEM CONFIDENCIAL",
        "<SignatureValue>",
        "<X509Certificate>",
        "<TED",
        "<FRMT",
        "TOY-CERT-DER-BYTES",
    ];
    for needle in forbidden {
        assert!(
            !joined.contains(needle),
            "SEC-02 violation: tracing leaked forbidden content '{needle}' in:\n{joined}"
        );
    }
}

#[test]
fn tracing_client_lifecycle_redacts_tokens_and_xml() {
    let mut rng = OsRng;
    let emitter_priv = RsaPrivateKey::new(&mut rng, 1024).expect("emitter keygen");
    let emitter_pub = RsaPublicKey::from(&emitter_priv);
    let signer = ToySigner {
        private_key: emitter_priv,
    };
    let cert = ToyCert {
        public_key: emitter_pub,
    };

    let secret_token = "SECRET-TOKEN-987654321-DO-NOT-LOG";
    let secret_seed = "SECRET-SEED-000111222333";
    let emisor_rut = Rut::parse("76086428-5").expect("emisor rut");

    let seed_resp = format!(
        "<SII:RESPUESTA><SII:RESP_BODY><SEMILLA>{secret_seed}</SEMILLA></SII:RESP_BODY><SII:RESP_HDR><ESTADO>00</ESTADO></SII:RESP_HDR></SII:RESPUESTA>"
    );
    let token_resp = format!(
        "<SII:RESPUESTA><SII:RESP_BODY><TOKEN>{secret_token}</TOKEN></SII:RESP_BODY><SII:RESP_HDR><ESTADO>00</ESTADO></SII:RESP_HDR></SII:RESPUESTA>"
    );
    let upload_ok_resp =
        "<RECEPCIONDTE><STATUS>0</STATUS><TRACKID>555000111</TRACKID></RECEPCIONDTE>";
    let upload_rej_resp =
        "<RECEPCIONDTE><STATUS>5</STATUS><DETAIL>Token invalido</DETAIL></RECEPCIONDTE>";
    let status_resp = "<SII:RESPUESTA><SII:RESP_HDR><ESTADO>EPR</ESTADO><GLOSA>Envio Procesado</GLOSA><TRACKID>555000111</TRACKID></SII:RESP_HDR><SII:RESP_BODY><ACEPTADOS>1</ACEPTADOS><RECHAZADOS>0</RECHAZADOS></SII:RESP_BODY></SII:RESPUESTA>";

    let queue = Arc::new(Mutex::new(VecDeque::from([
        Response::new(200, seed_resp.into_bytes()),
        Response::new(200, token_resp.into_bytes()),
        Response::new(200, upload_ok_resp.as_bytes().to_vec()),
        Response::new(200, upload_rej_resp.as_bytes().to_vec()),
        Response::new(200, status_resp.as_bytes().to_vec()),
    ])));
    let transport = MemoryTransport::new();
    let queue_clone = Arc::clone(&queue);
    transport.register_handler(move |_| {
        queue_clone
            .lock()
            .ok()
            .and_then(|mut q| q.pop_front())
            .map(Ok)
    });

    let subscriber = RecordingSubscriber::default();

    tracing::subscriber::with_default(subscriber.clone(), || {
        let client = SiiClient::new(Ambiente::Certificacion, transport);
        let semilla = client.obtener_semilla().expect("semilla");
        let solicitud: SolicitudToken = semilla.firmar(&signer, &cert).expect("sign seed");
        let token = client
            .obtener_token_con_solicitud(&solicitud)
            .expect("token");

        let fake_signed_envio = b"<EnvioDTE><SetDTE/><Signature>sig</Signature></EnvioDTE>";
        let upload_ok = client
            .enviar_raw(emisor_rut, emisor_rut, fake_signed_envio, &token)
            .expect("upload ok");
        assert!(matches!(upload_ok, ResultadoUpload::Recibido(_)));

        let upload_rej = client
            .enviar_raw(emisor_rut, emisor_rut, fake_signed_envio, &token)
            .expect("upload rej");
        assert!(matches!(upload_rej, ResultadoUpload::Rechazado(_)));

        let estado = client
            .estado_con_rut(emisor_rut, "555000111", &token)
            .expect("estado");
        assert!(matches!(estado, EstadoEnvio::Aceptado(_)));

        let unsigned = b"<EnvioDTE><SetDTE/></EnvioDTE>";
        assert!(
            client
                .enviar_raw(emisor_rut, emisor_rut, unsigned, &token)
                .is_err()
        );
    });

    let joined = subscriber.snapshot().join("\n");
    assert!(
        joined.contains("acquired SII authentication seed"),
        "missing seed event: {joined}"
    );
    assert!(
        joined.contains("obtained SII session token"),
        "missing token event: {joined}"
    );
    assert!(
        joined.contains("uploaded envelope to SII") && joined.contains("track_id=555000111"),
        "missing upload ok event: {joined}"
    );
    assert!(
        joined.contains("SII rejected envelope upload") && joined.contains("status=5"),
        "missing upload rejected event: {joined}"
    );
    assert!(
        joined.contains("queried SII envelope status") && joined.contains("estado=EPR"),
        "missing status event: {joined}"
    );
    assert!(
        joined.contains("refused to upload unsigned envelope"),
        "missing unsigned refusal event: {joined}"
    );

    for needle in [secret_token, secret_seed, "<EnvioDTE>", "<SetDTE/>"] {
        assert!(
            !joined.contains(needle),
            "SEC-02 violation: tracing leaked forbidden content '{needle}' in:\n{joined}"
        );
    }
}
