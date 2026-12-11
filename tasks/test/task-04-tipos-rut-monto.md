# TASK-TEST-04 — Reforzar pruebas: RUT, `Monto` y fechas en `types.rs`

**Estado:** ⬜ pendiente · **Depende de:** QA-01 · **Prioridad:** P2

## Por qué
La primera corrida de `cargo mutants` (QA-01, 2026-12-11) dejó 39 mutantes sobrevivientes en `crates/sii/src/types.rs`.
Sobreviven mutantes en los límites de `Rut::from_number` y del parseo del cuerpo del RUT, en los predicados y operaciones con control de desborde de `Monto`, en sus conversiones y en `parse_timestamp`.

## Qué hacer
- Límites de `Rut::from_number` (0, 1, 99.999.999 y 100.000.000) y, en `parse_body`, cuerpos con punto al inicio o al final, grupos de largo distinto de 3, más de 8 dígitos y cero a la izquierda.
- `Monto::is_zero`, `is_positive`, `is_negative` con -1, 0 y 1; `checked_sub`, `checked_mul`, `checked_div` con resultados `Some` y desbordes; conversiones desde `i64`, `u32`, `u64`, `usize` y texto con valores distintos de cero.
- `parse_timestamp` con separadores incorrectos y `ManualClock::set_time` observado por una lectura posterior.
- Volver a correr `cargo mutants` sobre `types.rs` (ver `.github/workflows/quality.yml`) y dejar en el reporte
  los mutantes que siguen vivos con su justificación (equivalentes o sin efecto observable).

## Criterios de aceptación
- [ ] Los mutantes de la lista quedan detectados o justificados como equivalentes en el reporte.
- [ ] No cambia código de producto salvo que una prueba encuentre un defecto real (se reporta aparte).
- [ ] Workspace verde según AGENTS.md §8.

## Mutantes sobrevivientes (QA-01, 2026-12-11)

```text
types.rs:90:24: replace || with && in Rut::from_number
types.rs:90:19: replace == with != in Rut::from_number
types.rs:90:34: replace > with == in Rut::from_number
types.rs:90:34: replace > with < in Rut::from_number
types.rs:90:34: replace > with >= in Rut::from_number
types.rs:180:27: replace > with >= in Rut::format_with_dots
types.rs:204:65: replace || with && in parse_body
types.rs:204:38: replace || with && in parse_body
types.rs:209:29: replace || with && in parse_body
types.rs:209:44: replace > with == in parse_body
types.rs:232:25: replace || with && in parse_body
types.rs:236:20: replace > with == in parse_body
types.rs:236:20: replace > with < in parse_body
types.rs:236:20: replace > with >= in parse_body
types.rs:317:9: replace Monto::is_zero -> bool with true
types.rs:317:9: replace Monto::is_zero -> bool with false
types.rs:317:16: replace == with != in Monto::is_zero
types.rs:324:9: replace Monto::is_positive -> bool with true
types.rs:324:9: replace Monto::is_positive -> bool with false
types.rs:324:16: replace > with == in Monto::is_positive
types.rs:324:16: replace > with < in Monto::is_positive
types.rs:324:16: replace > with >= in Monto::is_positive
types.rs:331:9: replace Monto::is_negative -> bool with true
types.rs:331:9: replace Monto::is_negative -> bool with false
types.rs:331:16: replace < with == in Monto::is_negative
types.rs:331:16: replace < with > in Monto::is_negative
types.rs:331:16: replace < with <= in Monto::is_negative
types.rs:367:9: replace Monto::checked_sub -> Option<Self> with None
types.rs:376:9: replace Monto::checked_mul -> Option<Self> with None
types.rs:385:9: replace Monto::checked_div -> Option<Self> with None
types.rs:385:20: replace == with != in Monto::checked_div
types.rs:492:9: replace <impl FromStr for Monto>::from_str -> Result<Self, Self::Err> with Ok(Default::default())
types.rs:499:9: replace <impl From<i64> for Monto>::from -> Self with Default::default()
types.rs:506:9: replace <impl From<u32> for Monto>::from -> Self with Default::default()
types.rs:514:9: replace <impl TryFrom<u64> for Monto>::try_from -> Result<Self, Self::Error> with Ok(Default::default())
types.rs:524:9: replace <impl TryFrom<usize> for Monto>::try_from -> Result<Self, Self::Error> with Ok(Default::default())
types.rs:553:9: replace ManualClock::set_time with ()
types.rs:603:20: replace != with == in parse_timestamp
types.rs:618:25: replace != with == in parse_timestamp
```

## Reporte
