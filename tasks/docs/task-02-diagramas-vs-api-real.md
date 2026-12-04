# TASK-DOCS-02 — Diagramas y `public-api.md` contra la API real

**Estado:** ⬜ pendiente · **Prioridad:** P2 · **Depende de:** HDOC-02

## Contexto
HDOC-02 detectó que los diagramas de HDOC-01 siguen la API objetivo, no la implementada: no existen
`DteFirmado` ni `DteTimbrado::firmar` (se firma con `sign_dte`); `EnvioDte::nuevo` tiene otros parámetros;
`Signer::sign` recibe solo los datos; el ID es `F{folio}T{tipo}`; `REC` se clasifica como en proceso; no existe
`AceptadoConReparos`. También: `architecture.md` menciona un módulo `folio` inexistente e `implementation-status.md`
está atrasado.

## Qué hacer
Corregir los `.puml` (y regenerar PNG/SVG cuando haya PlantUML), `public-api.md`, `architecture.md` e
`implementation-status.md`, y la tabla de diferencias del informe de diagramas.

## Reporte
_(lo completa el implementador)_
