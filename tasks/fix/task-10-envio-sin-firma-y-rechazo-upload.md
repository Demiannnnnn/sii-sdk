# TASK-FIX-10 — Envío sin firma y rechazo del upload

**Estado:** ✅ terminada · **Prioridad:** P1

## Contexto
La revisión de HDOC-02 (2026-12-04) encontró en el código:
1. `SiiClient::enviar` sube el sobre **sin firmar** si no se llamó `with_signed_xml`.
2. Un rechazo del upload (`STATUS` ≠ 0) vuelve como `Error::Transport`, no como un valor de dominio que el
   llamador pueda distinguir de una falla de red.

## Qué hacer
- `enviar` exige un sobre firmado: sin firma devuelve un error tipado (no sube nada). Elegir el diseño más simple
  que lo garantice (p. ej. tipo `EnvioFirmado` o validación previa) sin romper la API pública más de lo necesario;
  si rompe la API, documentarlo en `CHANGELOG`/`public-api.md`.
- El rechazo con `STATUS` ≠ 0 se modela como valor/variante de dominio con el código y la glosa del SII.
- Tests con el simulador (`SIM-01`) para ambos casos.

## Criterios de aceptación
- Ningún camino sube un sobre sin firmar. Rechazo distinguible de error de transporte. Gates de AGENTS.md en verde.

## Reporte
**Qué se hizo**
- `SiiClient::{enviar, enviar_boleta}` ya no serializan ni suben un sobre sin firmar: exigen el XML firmado
  (`with_signed_xml`/`set_signed_xml`); sin él devuelven `Err(Error::EnvioSinFirma)` sin petición.
- `enviar_raw` (camino común de los tres y de la CLI `--envio`) verifica que el último hijo de la raíz sea
  `<Signature>` (con o sin prefijo); las firmas internas de los DTE dentro de `SetDTE` no cuentan. Si no,
  `Err(Error::EnvioSinFirma)` sin petición. Chequeo estructural: la validez criptográfica la juzga el SII.
- Nuevo valor de dominio `ResultadoUpload::{Recibido(TrackId), Rechazado(RechazoUpload { status, glosa })}`
  (ADR-04/API-02); `STATUS` ≠ 0 ya no es `Error::Transport`. Respuesta sin `<STATUS>` → `Error::Xml`.
- CLI `sii envio enviar`: informa el rechazo con STATUS y glosa; `EnvioSinFirma` va como error de firma.

**Archivos**: `crates/sii/src/{client.rs,error.rs,lib.rs}`, `crates/sii-cli/src/commands/envio.rs`,
`crates/sii/tests/client_transport.rs`, `crates/sii-sim/tests/simulator_tests.rs`, `CHANGELOG.md`,
`.ai-context/public-api.md`, `README.md`, `docs/md/simulator-spec.md`,
`docs/informes/informe-tecnico/informe-tecnico.tex`.

**Comandos (§8)**
- `cargo fmt --all --check`: OK.
- `cargo clippy --workspace --all-targets --all-features -- -D warnings`: OK, 0 warnings.
- `cargo clippy -p sii --no-default-features -- -D warnings`: OK.
- `cargo test --workspace --all-features`: 165 passed; 0 failed; 0 ignored (sii lib 47, sii-sim 13, …).
- `RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps --all-features`: OK.
- `docs/build-docs.sh --check`: NO ejecutado (este equipo no tiene PlantUML ni LaTeX).

**Tests nuevos**: `client::tests::{test_parse_upload_response_missing_status_is_xml_error, test_has_root_signature}`;
`client_transport::{test_upload_transport_failure_is_err, test_enviar_unsigned_envelope_sends_nothing}`;
`simulator_tests::test_enviar_sin_firma_no_sube_nada` (sin firma → `EnvioSinFirma`, `sim.uploads()` vacío).

**Tests existentes ajustados (imprescindible, el contrato cambió)**
- `client::tests::test_parse_upload_response_{ok,rejected}`: leen `ResultadoUpload`; el rechazo ahora
  afirma `RechazoUpload { status: "5", glosa }` en vez de `Error::Transport`.
- `client_transport::test_upload_rejection_returns_err` → renombrado `test_upload_rejection_is_domain_value`;
  usa un sobre con `<Signature>` raíz (antes `<xml></xml>`, que ahora se rechaza antes de subir).
- `simulator_tests::{test_scenario_token_invalido, test_scenario_upload_rechazado}`: suben un sobre firmado
  real con `enviar` y afirman `Rechazado` con STATUS 5 / 1 y glosa exacta (antes `is_err` + texto).
- Llamadas `enviar(...)?` en flujos completos: `.track_id().cloned().ok_or(...)?`. Ningún assert quitado.

**Decisiones**
- Variante `Error::EnvioSinFirma` (dato mal formado → `Err`) y no un tipo `EnvioFirmado`: menor ruptura y
  cubre también `enviar_raw`/CLI. El rechazo es `Ok(ResultadoUpload::Rechazado)` por ADR-04 (no un `Err`).
- API rota (0.x): tipo de retorno de `enviar*`; documentado en `CHANGELOG.md` y `.ai-context/public-api.md`
  (la tarea lo pide pese a que `.ai-context/` es protegido; cambio de una línea).

**Pendientes**
- Diagramas `docs/diagramas/fuentes/{secuencia-emision-envio,clases-dominio}.puml` aún muestran
  `Ok(TrackId)`; no se editaron porque aquí no hay PlantUML para regenerar SVG/PNG (romperían `--check`).
  Actualizarlos y correr `docs/build-docs.sh` donde haya PlantUML.
- El ejemplo del README ya traía `obtener_token(signer)` desactualizado (previo, fuera de alcance).
