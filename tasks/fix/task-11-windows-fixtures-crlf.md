# TASK-FIX-11 — CI Windows: fixtures XML convertidos a CRLF rompen TED y firma

**Estado:** ✅ (2026-12-07, Claude) · **Depende de:** — · **Prioridad:** P1

## Por qué
El CI de `develop-AGENTS` está rojo desde al menos 2026-12-04 solo en `windows-latest`:
`tests/ted.rs` → `test_ted_parse_roundtrip_with_fixture` y `test_ted_pdf417_data_byte_for_byte_against_fixture`
(`Crypto("TED FRMT digital signature verification failed")`). Ubuntu y macOS pasan.

Causa: no había `.gitattributes`; el checkout de Windows usa `core.autocrlf=true` y convierte los fixtures XML
a CRLF. El `DD` firmado deja de ser el mismo byte a byte y la firma `FRMT` no verifica.

## Qué se hizo
- `.gitattributes`: `crates/*/tests/fixtures/**` y `tests/fixtures/**` con `-text` (sin conversión de fin de
  línea). No cambia código ni tests.

## Reporte
- Verificado con `gh workflow run CI --ref dev/fix-11` (los tres sistemas) antes de integrar; resultado abajo.
