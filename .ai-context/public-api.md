# API pública — sii-sdk

Contrato con quien usa el crate `sii`. Mantener estable; cambios incompatibles solo con bump mayor y nota en
`CHANGELOG.md`. Lo que no está aquí es `pub(crate)`. Desde DOCS-02 (2026-12) este documento **describe la API
implementada** (verificada contra `crates/sii/src/lib.rs`); la fuente definitiva de cada firma es el código y su
`cargo doc`. Las brechas que quedan contra lo planificado están en `implementation-status.md`.

## Tipos base (`sii::types`, `sii::codes`)

- `Rut` — RUT chileno validado (DV módulo 11). `Rut::new(number: u32, dv: char)`, `Rut::parse("76.086.428-5") -> Result<Rut, Error>`, `number()`, `dv()`, `format_with_dots()`.
- `Monto` — newtype `Monto(i64)` de pesos CLP. `from_pesos`, `as_pesos`, aritmética sin `f64`: `checked_*` (`Option`) y `add_monto`/`sub_monto`/`mul_scalar`/`iva_19`/`total_con_iva` (`Result`).
- `TipoDte` — enum (`FacturaAfecta=33`, `FacturaExenta=34`, `Boleta=39`, `BoletaExenta=41`, `GuiaDespacho=52`, `NotaDebito=56`, `NotaCredito=61`) con `code()`, `is_boleta()`, `requires_reference()`, etc.
- `Ambiente` — `Certificacion` | `Produccion`; URLs por ambiente: `seed_url()`, `token_url()`, `upload_url()`, `query_status_url()`.
- `Clock` (trait `now() -> OffsetDateTime`) y `ManualClock` — la hora se inyecta (sans-IO).
- `Error` — error de la librería (`thiserror`), variantes tipadas (`FolioOutOfRange`, `CafSignature`, `DteValidation`, `Xml`, `Crypto`, `Signature`, `Auth`, `EnvioSinFirma`, `Transport`, …).

## CAF y timbre (`sii::caf`, `sii::ted`)

- `Caf::parse(xml: &[u8]) -> Result<Caf, Error>` — lee rango y llave; **no** verifica la firma `FRMA`.
- `Caf::parse_and_verify(xml, &RsaPublicKey) -> Result<Caf, Error>` o `caf.verificar_firma(&RsaPublicKey)` — verifica la `FRMA` con la llave pública del SII (`Error::CafSignature`).
- `Caf::rango() -> (u64, u64)`, `Caf::tipo() -> TipoDte`, `Caf::contiene(folio) -> bool`, `Caf::verificar_folio(folio) -> Result<(), Error>` (`Error::FolioOutOfRange`).
- `Caf::sign_ted(&[u8]) -> Result<Vec<u8>, Error>` y `Caf::signer() -> &dyn Signer` (la llave RSA del CAF, sin revelarla; RSA-SHA1 exigido por el SII).
- `Ted::new(Dd, &Caf)`, `Ted::parse(xml)`, `Ted::raw_ted()`, `Ted::pdf417_data() -> &[u8]`, `Ted::verificar_firma(&RsaPublicKey)`; `Dd` es el bloque `<DD>` (`Dd::from_dte`, `Dd::builder()`).

## DTE (`sii::dte`)

- Builders tipados por tipo, p. ej. `Dte::factura_afecta() -> FacturaAfectaBuilder` (`.folio()`, `.emisor()`, `.receptor()`, `.item()`, `.build() -> Result<Dte, Error>`), que validan reglas (DTE-02). También `factura_exenta`, `boleta`, `boleta_exenta`, `guia_despacho`, `nota_debito`, `nota_credito`.
- `Dte::to_xml() -> Result<Vec<u8>, Error>` — XML del SII sin timbrar ni firmar. El ID del `<Documento>` es `F{folio}T{tipo}` (reemplazable con `documento_id` en los builders).
- `Dte::timbrar(&Caf, folio: u64, clock: &impl Clock) -> Result<DteTimbrado, Error>` — agrega el `<TED>`. Verifica rango del folio, tipo y RUT emisor del CAF y que haya líneas; **no** verifica la `FRMA` (se hace al cargar el CAF).
- `DteTimbrado::to_xml() -> Result<Vec<u8>, Error>` — XML con el `<TED>`, aún sin firma XMLDSig.
- `DteTimbrado::ted() -> &Ted`, `DteTimbrado::ted_pdf417_data() -> &[u8]` — datos para el PDF417 (el host genera el bitmap).
- **No existe un tipo `DteFirmado` ni `DteTimbrado::firmar`:** el DTE firmado es un `Vec<u8>` obtenido con `signature::sign_dte` (ver abajo).

## Firma (`sii::signature`)

- `trait Signer` — `sign(&self, data: &[u8]) -> Result<Vec<u8>, Error>`: firma bytes con la llave del emisor (lo implementa `Caf` para el TED, `SiiIdentity` —feature `pkcs12`— o uno de prueba). El algoritmo/`digest` no se pasa al `Signer`: va en `SignatureOptions`.
- `trait Certificate` — `raw_der() -> &[u8]` y `public_key() -> Result<RsaPublicKey, Error>`: expone el certificado X.509 para incrustarlo en la firma. `X509Certificate` es la implementación en memoria.
- `SignatureOptions { signature_algorithm, digest_algorithm }` (`Default` = RSA-SHA1; `for_ambiente(Ambiente)`).
- `sign_dte(xml: &[u8], signer: &dyn Signer, cert: &dyn Certificate) -> Result<Vec<u8>, Error>` — firma el `<Documento ID>` del DTE (RSA-SHA1) e inserta `<Signature>` como hija de `<DTE>`; `sign_dte_with_options` admite `SignatureOptions`.
- `sign`, `sign_targeting_before`, `sign_enveloped`, `canonicalize` — primitivas XMLDSig/C14N.
- `verify(xml: &[u8]) -> Result<bool, Error>` y `verify_by_reference(xml, id)` — verifican una firma XMLDSig.

## Envío y libros (`sii::envio`, `sii::libro`)

- `EnvioDte::nuevo(rut_emisor: Rut, rut_envia: Rut, fch_resol: Date, nro_resol: u32)` → `agregar(tipo: TipoDte, signed_dte_xml: &[u8])` por cada DTE firmado con `sign_dte` → `firmar(clock: &dyn Clock, signer, cert, SignatureOptions) -> Result<Vec<u8>, Error>` (firma `<SetDTE ID="SetDoc">`; también `to_xml(clock)` sin firmar) → `with_signed_xml(bytes)` / `set_signed_xml` para adjuntar el sobre firmado antes de enviarlo.
- `EnvioBoleta` análogo para boletas (39/41); `EnvioDte` rechaza boletas y viceversa (`Error::DteValidation`).
- `LibroCompraVenta::nuevo(rut_emisor, rut_envia, PeriodoTributario, fch_resol, nro_resol, TipoOperacion)` → `agregar_dte`/`agregar_detalle`/`agregar_totales` → `firmar(clock, signer, cert, options)` — resumen mensual IECV.

## Intercambio (`sii::intercambio`)

- `EnvioRecibido::parse(xml) -> Result<EnvioRecibido, Error>` — sobre de otro emisor, en ISO-8859-1 o UTF-8. `firma()` y
  `DteRecibido::firma()` devuelven `EstadoFirma::{Valida, Invalida, Ausente}`; una firma mala no es `Err`. `documentos()`, `digest()`,
  `evaluar(receptor)` y `recepcion(receptor, archivo, cod_envio, clock) -> RecepcionEnvio`.
- `RespuestaDte::recepcion_envio(CaratulaRespuesta, RecepcionEnvio)` y `RespuestaDte::resultados(CaratulaRespuesta, Vec<ResultadoDte>)` →
  `firmar(clock, signer, cert, options) -> Result<Vec<u8>, Error>` (ISO-8859-1). `RecepcionEnvio::ilegible` para lo que no se pudo leer;
  `con_estado`, `con_estado_dte` y `con_glosa` para lo que solo sabe el host.
- `EnvioRecibos::nuevo(CaratulaRespuesta, Vec<Recibo>)` → `firmar(…)`: firma cada recibo y el conjunto (Ley 19.983).
- `EnvioDte::con_receptor(Rut)` dirige un sobre a un cliente. `codificar_iso_8859_1(xml)` deja el archivo en la codificación que declara.

## Auth y cliente (`sii::auth`, `sii::client`, `sii::transport`; red tras feature `http`)

- `Semilla::parse_xml(xml)`, `semilla.firmar(&dyn Signer, &dyn Certificate) -> Result<SolicitudToken, Error>` (o `auth::firmar_semilla`); `Token::parse_xml(xml)`.
- `SiiClient::<T: Transport>::new(ambiente, transport)` (y `with_rut(Rut)` para la consulta de estado) con:
  - `obtener_token(&dyn Signer, &dyn Certificate) -> Result<Token, Error>` (semilla → firma → token; `obtener_semilla` y `obtener_token_con_solicitud` por separado),
  - `enviar(&EnvioDte, &Token) -> Result<ResultadoUpload, Error>` (también `enviar_boleta(&EnvioBoleta, &Token)` y `enviar_raw(rut_sender, rut_company, xml, &Token)`): exige el sobre firmado (`with_signed_xml`); sin firma → `Err(Error::EnvioSinFirma)` sin petición. `ResultadoUpload::Recibido(TrackId)` | `ResultadoUpload::Rechazado(RechazoUpload { status, glosa })` si `STATUS` ≠ 0 (ADR-04, TASK-FIX-10),
  - `estado(impl Into<TrackId>, &Token) -> Result<EstadoEnvio, Error>` (y `estado_con_rut(rut, track_id, &Token)`), donde `EstadoEnvio` es `Aceptado(DetalleEnvio)` | `Rechazado(DetalleEnvio)` | `EnProceso(DetalleEnvio)` (ADR-04). La clasificación (`client::classify_estado`): `EPR` con rechazados > 0 → `Rechazado`, con aceptados o reparos > 0 → `Aceptado`, sin contadores → `EnProceso`; `REC`, `PRD`, `PDR` → `EnProceso`; `SOK`, `CRT`, `FOK` (pasos intermedios) y los códigos negativos (error de la consulta) → `EnProceso` (FIX-14); `RCT`, `RFR`, `RSC`, `RCH` y otros códigos `R*` → `Rechazado`. **No existe `AceptadoConReparos`:** los reparos quedan en `DetalleEnvio.reparos`. El SDK no reintenta: la consulta periódica es del host,
  - `DetalleEnvio` — `track_id`, `estado`, `glosa`, `tipo_docto`, `informados`, `aceptados`, `rechazados`, `reparos`, `num_atencion`, `raw_xml`.
- `trait Transport` (`send(&Request) -> Result<Response, Error>`) — `MemoryTransport` (tests), `HttpTransport` (feature `http`), `SimTransport` (crate `sii-sim`).
- El SDK no controla la vigencia del token: el host lo renueva cuando el SII lo rechace.

## Cargador de identidad (`sii::cert_loader`, feature `pkcs12`)

- `SiiIdentity::from_pkcs12(pfx: &[u8], password: &str, Ambiente)` / `from_pem(cert_pem, key_pem, Ambiente)` — implementa `Signer` + `Certificate`. Nunca se usa dentro del núcleo sans-IO.
