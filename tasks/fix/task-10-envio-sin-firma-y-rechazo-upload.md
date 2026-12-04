# TASK-FIX-10 — Envío sin firma y rechazo del upload

**Estado:** ⬜ pendiente · **Prioridad:** P1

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
_(lo completa el implementador)_
