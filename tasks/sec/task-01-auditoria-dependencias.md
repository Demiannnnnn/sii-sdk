# TASK-SEC-01 — Auditoría de dependencias, escaneo de secretos y SECURITY.md

**Estado:** ⬜ pendiente · **Depende de:** — · **Prioridad:** P1 (repositorio público)

## Por qué
El informe de seguridad (HDOC-03, 2026-12-07) encontró que el CI no corre `cargo audit`, `cargo deny` ni escaneo
de secretos. La dependencia `rsa` 0.9.x tiene el aviso RUSTSEC-2023-0071 (Marvin, canal lateral de tiempo), sin
confirmar si aplica a nuestro uso (solo firma PKCS#1 v1.5 con llave local). No existe `SECURITY.md`.

## Qué hacer
- CI (`ci.yml` o `security.yml`, con `push` a `develop-AGENTS` filtrado por `Cargo.lock` y semanal):
  - `cargo audit` (o `cargo deny check advisories`).
  - `cargo deny check licenses bans sources` con `deny.toml`. Licencias permitidas compatibles con
    `MIT OR Apache-2.0`.
  - `gitleaks` sobre el historial.
- RUSTSEC-2023-0071: documentar en `deny.toml` una excepción justificada (la firma ocurre en el equipo del
  emisor, sin oráculo remoto de descifrado) o reemplazar la dependencia si el análisis lo exige. Actualizar el
  informe de seguridad.
- `SECURITY.md`: versiones soportadas, canal privado de reporte (GitHub Security Advisories) y plazos.
- Feature `tracing` vacía: implementar trazas con la misma redacción que `Debug`, o quitarla antes de 1.0
  (decidir y documentar).

## Criterios de aceptación
- [ ] El CI falla ante un aviso nuevo sin excepción justificada.
- [ ] `SECURITY.md` existe y está enlazado desde el README.
- [ ] Informe de seguridad actualizado (brechas cerradas o con su justificación).

## Reporte
