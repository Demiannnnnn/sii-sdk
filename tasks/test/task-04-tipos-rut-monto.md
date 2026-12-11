# TASK-TEST-04 — Reforzar pruebas: RUT, `Monto` y fechas en `types.rs`

**Estado:** ✅ terminada · **Depende de:** QA-01 · **Prioridad:** P2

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
- [x] Los mutantes de la lista quedan detectados o justificados como equivalentes en el reporte.
- [x] No cambia código de producto salvo que una prueba encuentre un defecto real (se reporta aparte).
- [x] Workspace verde según AGENTS.md §8.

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

### Resumen
- 9 pruebas nuevas en `#[cfg(test)] mod tests` de `crates/sii/src/types.rs` (donde `.ai-context/conventions.md` §5
  ubica las de types), escritas desde DTE-03/DTE-04 y la rustdoc de cada función:
  - `Rut::from_number` en 0, 1, 99.999.999, 100.000.000 y `u32::MAX`.
  - `Rut::parse` con el DV correcto calculado, para que solo el cuerpo decida: punto al inicio o al final, grupo
    vacío, primer grupo de más de 3, grupos de largo distinto de 3, 9 dígitos con y sin puntos, cero a la izquierda
    con y sin puntos ⇒ `InvalidRut`; `100.000`, `1.000`, `99.999.999`, `99999999` y `1` válidos.
    (Varios casos inválidos existentes tenían un DV incorrecto, por eso fallaban por el DV y no por el cuerpo.)
  - `format_with_dots` con 1, 6, 7 y 8 dígitos.
  - `Monto::is_zero`/`is_positive`/`is_negative` con -1, 0 y 1; `checked_sub`, `checked_mul`, `checked_div` con
    resultados `Some` (también negativos) y con desborde o división por cero; `FromStr`, `From<i64>`,
    `From<u32>`, `TryFrom<u64>` (también `u64::MAX` ⇒ error) y `TryFrom<usize>` con valores distintos de cero.
  - `parse_timestamp` con separador de fecha/hora y de hora incorrectos o con partes de más/menos;
    `ManualClock::set_time` observado por `now()`.
- Sin cambios en código de producto: ninguna prueba encontró un defecto.

### Mutación (`cargo mutants --workspace --all-features -f crates/sii/src/types.rs`, cargo-mutants 27.1.0)
- Antes (QA-01): 66,4 %. Después: 115 detectados, 3 tiempo agotado, 4 sobreviven, 17 no compilan.
  Puntaje 94,3 % (115/122 viables; 96,7 % si se cuentan los tiempos agotados como detectados).
- Tiempo agotado (detectados por cuelgue): `types.rs:27:18` (`>` → `==` y `>=`) y `:31:16` (`/=` → `%=`) en
  `compute_dv`, que dejan el bucle sin terminar.
- Sobrevivientes, equivalentes:
  - `types.rs:180:27` (`>` → `>=` en `format_with_dots`): cuando `count == first_group_len` la primera condición del
    `||` ya es verdadera, así que el cambio nunca altera el resultado.
  - `types.rs:204:38` y `:204:65` (`||` → `&&` en la revisión de punto inicial/final/doble de `parse_body`): esos
    cuerpos ya los rechaza la revisión siguiente de largo de grupos (primer grupo vacío o grupo de largo distinto de
    3). Las pruebas los cubren igual por si esa segunda revisión cambia.
  - `types.rs:236:20` (`>` → `>=` en la revisión de cero a la izquierda): con un solo dígito que empieza con `0` el
    número es 0 y ya se rechazó antes.

### Archivos
- `crates/sii/src/types.rs` (solo el módulo de pruebas)
- `tasks/test/task-04-tipos-rut-monto.md` (estado y reporte)

### Resultado real de cada comando de AGENTS.md §8
```
cargo fmt --all --check                                             -> sin salida (ok)
cargo clippy --workspace --all-targets --all-features -- -D warnings -> Finished, 0 warnings
cargo clippy -p sii --no-default-features -- -D warnings            -> Finished, 0 warnings
cargo test --workspace --all-features                               -> 206 passed, 0 failed, 0 ignored
RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps --all-features -> Generated target/doc/sii/index.html
```

### Decisiones
- Los casos de RUT inválido usan el DV correcto (calculado con `compute_dv`) para que la prueba falle por el cuerpo.
- Observación, sin prueba ni cambio: `Monto::parse` quita todos los puntos sin validar su posición (`"1.2.3"` ⇒ 123).
  No lo pide esta tarea; queda anotado por si se quiere el mismo rigor que en el RUT.

### Pendientes
- Ninguno.
