# TASK-INTER-01: Intercambio entre contribuyentes (respuesta, resultado y recibo de mercaderías)

| Atributo | Detalle |
|:--|:--|
| **ID** | `INTER-01` |
| **Estado** | ⬜ pendiente |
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
