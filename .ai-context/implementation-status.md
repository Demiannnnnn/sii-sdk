# Estado de implementación — sii-sdk

Qué existe en el código hoy vs. lo que el SDK debe ser. Lo mantiene el orquestador al integrar cada tarea.

> **2026-12-08 — todas las tareas de código integradas en `develop-AGENTS` salvo CERT-99 (manual del dueño).**
> 165 pruebas en verde (151 `#[test]` + 14 doc-tests; `cargo test --workspace --all-features`), CI verde en
> Ubuntu, macOS y Windows desde FIX-11. DOCS-02 alinea diagramas, `public-api.md` y `architecture.md` con la
> API implementada. Pendientes: QA-01 (cobertura/mutación), SEC-01 (auditoría de dependencias, `SECURITY.md`).

## Mapa tarea → módulo

| Módulo / artefacto | Tarea | Estado | Notas |
|:--|:--|:--|:--|
| Workspace, lints, CI, 3 crates | INFRA-01 | ✅ | |
| `types`, `codes` (`Rut` DV mód. 11, `Monto` i64, `TipoDte`, `Ambiente` + URLs por ambiente) | CORE-01 | ✅ | |
| `caf` (parse, rango, llave RSA, FRMA) | CAF-01 | ✅ | fixture CAF ficticio |
| `dte` 33/34 | DTE-01 | ✅ | XML byte a byte vs fixture |
| `dte` 39/41/52/56/61 | DTE-02 | ✅ | notas exigen `Referencia` |
| `ted` (DD, FRMT RSA-SHA1, datos PDF417) | TED-01 | ✅ | |
| `signature` (XMLDSig, C14N, `sign`, `sign_dte`, `sign_enveloped`, `sign_targeting_before`, `verify`, `verify_by_reference`) | SIG-01 (+ENVIO-01) | ✅ | |
| `auth` (semilla/token) | AUTH-01 | ✅ | |
| `envio` (`EnvioDte`/`EnvioBoleta`, carátula, `SubTotDTE`, firma sobre `SetDoc`) | ENVIO-01 | ✅ | implementada por Claude (respaldo) |
| `cert_loader` (`SiiIdentity` PEM + PKCS#12, feature `pkcs12`, crate `p12`) | CERT-LOADER-01 | ✅ | implementada por Claude (respaldo) |
| `libro` (IECV) | LIBRO-01 | ✅ | |
| `transport` + `client` (`SiiClient`, `MemoryTransport`, `HttpTransport` feature `http` con `ureq`) | TRANSPORT-01 | ✅ | `EstadoEnvio` como valor (ADR-04) |
| `sii-sim` (simulador en memoria y HTTP loopback, 6 escenarios) | SIM-01 | ✅ | |
| `sii-cli` (bin `sii`: `dte`, `envio`, `libro`) | CLI-01 | ✅ | |
| README por crate, `docs/md/release.md`, CHANGELOG | DOCS-01 | ✅ | |
| Envío sin firma rechazado (`Error::EnvioSinFirma`); rechazo de subida como valor (`ResultadoUpload::Rechazado`) | FIX-10 | ✅ | |
| Fixtures sin conversión CRLF en Windows (`.gitattributes`) | FIX-11 | ✅ | |
| Informes técnico, legal, seguridad, integración y pruebas | HDOC-01..04, DOCOPS-01 | ✅ | PDF/DOCX en la release `docs-latest` |
| Diagramas y `public-api.md` alineados con la API real; sin módulo `folio` en `architecture.md` | DOCS-02 | ✅ | verificado contra `crates/sii/src` |
| `intercambio` (leer `EnvioDTE`, `RespuestaDTE`, `EnvioRecibos`) y envíos de prueba en `sii-sim` | INTER-01 | 🟡 | en `dev/nube-1230-sin-probar`, sin compilar ni probar; falta validar con los `.xsd` del SII |
| `xml_doc`: C14N en su lugar, timbre y subida en ISO-8859-1 | FIX-12 | 🟡 | en `dev/nube-1230-sin-probar`; antes, un DTE con acentos no se podía firmar y la firma del sobre no seguía la norma |
| Certificación real contra maullin | CERT-99 | ⬜ (dueño) | |

## Contrato del simulador (insumo para SIM-01)

El simulador implementa `sii::Transport` y responde por sufijo de URL (válido para ambos ambientes):

| Endpoint | Método | Respuesta que el cliente sabe parsear |
|:--|:--|:--|
| `…/DTEWS/CrSeed.jws` | GET | `SII:RESPUESTA` con `ESTADO 00` y `SEMILLA` (ver `tests/fixtures/semilla-resp-ok.xml`) |
| `…/DTEWS/GetTokenFromSeed.jws` | POST (`<getToken><item><Semilla>` firmado) | `SII:RESPUESTA` con `TOKEN` o `ESTADO 11` (fixtures `token-resp-*`) |
| `…/cgi_dte/UPL/DTEUpload` | POST multipart (campo `archivo`, cookie `TOKEN=`) | `RECEPCIONDTE` con `STATUS 0` + `TRACKID`, o `STATUS≠0` + `DETAIL/ERROR` |
| `…/DTEWS/QueryEstUp.jws` | POST SOAP `getEstUp` (`TrackId`, `Token`) | SOAP con `getEstUpReturn` escapado que contiene `ESTADO` (`EPR`+`ACEPTADOS`/`RECHAZADOS`, `REC`…), clasificado por `client::classify_estado` |

## Brechas conocidas

- `cargo doc` avisa colisión de nombre entre la lib `sii` y el bin `sii` (bug conocido de cargo); `sii-cli` usa `doc = false` en el binario para evitarla.
- ~~El cliente usa URLs fijas por ambiente~~: resuelto en SIM-01/CLI-01 con `sii_sim::SimTransport::http(url)` como transporte.
- **No hay módulo `folio`:** el SDK solo valida un folio contra el rango del CAF (`Caf::verificar_folio`, `Dte::timbrar`); elegir el siguiente folio, persistir el estado y detectar el agotamiento es del host.
- `Dte::timbrar` no verifica la firma `FRMA` del CAF (se verifica al cargarlo con `Caf::parse_and_verify`).
- El SDK no reintenta ni espera: la consulta periódica del estado (`EPR`, `REC`, `PRD`, `PDR`, `-11` ⇒ `EnProceso`) y la renovación del token son del host.
- Hallazgos de HDOC-02 sin tarea: boleta 39 suma IVA sobre netos (validar en CERT-99), CI con `stable` sin fijar, `tracing` sin uso, fixtures duplicados.

## Decisiones de alcance pendientes del dueño

- Tipos de DTE adicionales (46, 110/111/112) y descarga automática de CAF: fuera del alcance inicial.
