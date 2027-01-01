# TASK-INTER-01: Intercambio entre contribuyentes (respuesta, resultado y recibo de mercaderías)

| Atributo | Detalle |
|:--|:--|
| **ID** | `INTER-01` |
| **Estado** | ✅ integrada el 2026-12-31 por el dueño, con sus correcciones (`3582d22`) |
| **Depende de** | SIG-01, ENVIO-01 |
| **Rama** | `dev/inter-01` |
| **Prioridad** | P1 |

## 1. Contexto

La certificación de un emisor ante el SII tiene una etapa de **intercambio**: el SII envía DTE de prueba y el
contribuyente debe responder con los documentos de intercambio firmados. Lo usa SII-03 de `gestion-comercial` (set de
certificación) y, después, la recepción de facturas de proveedores. Hoy el SDK emite, envía y consulta, pero no arma
estas respuestas.

## 2. Requerimientos

- **RF-01 Leer un `EnvioDTE` recibido:** parsear el sobre de otro emisor y sus DTE (carátula, documentos, TED), y
  validar la firma del sobre y de cada DTE (reusa SIG-01). Una firma inválida es un valor de dominio, no un pánico.
- **RF-02 `RespuestaDTE` con `RecepcionEnvio`:** acuse de recibo del sobre (estado del envío y de cada documento según
  los códigos del SII), firmado.
- **RF-03 `RespuestaDTE` con `ResultadoDTE`:** aprobación comercial o rechazo de cada documento (con glosa), firmado.
- **RF-04 `EnvioRecibos` (Ley 19.983):** recibo de mercaderías o servicios por documento (`Recibo` con `DocumentoRecibo`
  y la declaración legal), firmado por documento y en el sobre.
- **RF-05 Esquemas:** XML conforme a los esquemas oficiales de respuesta e intercambio (`RespuestaEnvioDTE_v10.xsd`,
  `EnvioRecibos_v10.xsd`, `Recibos_v10.xsd`); mismo estilo sans-IO, ISO-8859-1 y `Clock` inyectado que el resto.
- **RF-06 Simulador:** `sii-sim` puede entregar un `EnvioDTE` de prueba de "otro contribuyente" para ejercitar el flujo.

## 3. Tests

Fixture por cada tipo de respuesta (byte a byte); firma que verifica y detección de manipulación; sobre recibido con
firma inválida → rechazo con el código correcto; recorrido completo con el simulador (recibir → `RecepcionEnvio` →
`ResultadoDTE` → `EnvioRecibos`).

## 4. DoD

AGENTS.md §8. Documentar la API nueva en `.ai-context/public-api.md` y `docs/md/dte-spec.md`.

## Reporte

- **Estado:** programada en la rama `dev/nube-1230-sin-probar`, **sin compilar ni probar** (pedido del dueño, 2026-12-30: él prueba
  en local). Ningún comando de AGENTS.md §8 se corrió.
- **Hecho:** módulo `sii::intercambio` (`EnvioRecibido`, `RespuestaDte`, `EnvioRecibos` y sus códigos), `EnvioDte::con_receptor`,
  `sii_sim::envio_de_otro_contribuyente` con seis escenarios, y `docs/md/dte-spec.md` §10.
- **Pruebas escritas:** `crates/sii/tests/intercambio.rs`, `crates/sii-sim/tests/intercambio_tests.rs` y tres fixtures sin firma
  (`respuesta-recepcion.xml`, `respuesta-resultado.xml`, `envio-recibos.xml`).
- **Falta validar contra los esquemas oficiales (importante):** la nube no puede bajar los `.xsd` del SII. La estructura sale de los
  PDF oficiales y los nombres de etiqueta, de lo conocido de esos esquemas. En el Mac, con `schema_ic.zip` y `schema19983.zip` de
  la página "Formato XML de documentos electrónicos" del SII:
  `xmllint --noout --schema RespuestaEnvioDTE_v10.xsd <respuesta firmada>` y lo mismo con `EnvioRecibos_v10.xsd`. Los fixtures no
  llevan firma, así que darán un único error: falta `Signature`. Revisar sobre todo el texto exacto de `Declaracion`.
- **Decisiones (revertibles):**
  1. Una firma inválida, un RUT que no corresponde o un DTE repetido son valores, no errores: siempre se puede responder.
  2. La firma de un DTE se acepta tanto calculada dentro del sobre como fuera de él: hay emisores de las dos formas.
  3. Solo cuenta la firma que está al lado de lo que firma. Una firma válida en otra parte del archivo no sirve.
  4. Los textos largos se rechazan en vez de cortarse: un motivo cortado puede decir otra cosa.
  5. No se valida el certificado del emisor (vigencia, revocación, autorización del SII): es del host.
- **Hallazgo:** tres fallas de firma y acentos que ya estaban en el SDK. Corregidas en FIX-12 (`tasks/fix/task-12-firma-en-sobre-y-acentos.md`).

**Integrada el 2026-12-31.** El dueño la corrigió en su equipo (`3582d22`) y la unió a `develop-AGENTS-skip-ci`; lo que este
Reporte dice de "sin compilar ni probar" es de antes de eso.
