# TASK-TEST-01 — Reforzar pruebas: Clasificación de estado y respuesta de subida en `client.rs`

**Estado:** ✅ terminada · **Depende de:** QA-01 · **Prioridad:** P1

## Por qué
La primera corrida de `cargo mutants` (QA-01, 2026-12-11) dejó 50 mutantes sobrevivientes en `crates/sii/src/client.rs`.
Los rechazos y estados del SII son valores de dominio (ADR-04, API-02). Si `classify_estado` o el parseo de la respuesta de estado/subida cambian sin que falle ninguna prueba, un envío rechazado podría informarse como aceptado o en proceso.

## Qué hacer
- Una prueba por código de estado que distingue `classify_estado` (aceptado, rechazado, reparos, en proceso, desconocido), incluidos los casos límite de cada rama.
- Respuestas de estado y de subida con cada campo ausente o mal formado, y con fin de documento temprano.
- `EstadoEnvio::is_en_proceso`, `ResultadoUpload::is_rechazado` y `TrackId::as_ref` con asserts que fallen si devuelven otro valor.
- Volver a correr `cargo mutants` sobre `client.rs` (ver `.github/workflows/quality.yml`) y dejar en el reporte
  los mutantes que siguen vivos con su justificación (equivalentes o sin efecto observable).

## Criterios de aceptación
- [x] Los mutantes de la lista quedan detectados o justificados como equivalentes en el reporte.
- [x] No cambia código de producto salvo que una prueba encuentre un defecto real (se reporta aparte).
- [x] Workspace verde según AGENTS.md §8.

## Mutantes sobrevivientes (QA-01, 2026-12-11)

```text
client.rs:61:9: replace <impl AsRef<str> for TrackId>::as_ref -> &str with ""
client.rs:61:9: replace <impl AsRef<str> for TrackId>::as_ref -> &str with "xyzzy"
client.rs:156:9: replace ResultadoUpload::is_rechazado -> bool with true
client.rs:209:9: replace EstadoEnvio::is_en_proceso -> bool with true
client.rs:611:13: delete match arm Ok(Event::End(_)) in parse_upload_response
client.rs:613:13: delete match arm Err(e) in parse_upload_response
client.rs:604:60: replace match guard detail.is_empty() with true in parse_upload_response
client.rs:683:13: delete match arm Ok(Event::End(_)) in parse_estado_response
client.rs:685:13: delete match arm Err(e) in parse_estado_response
client.rs:673:25: delete match arm b"TIPO_DOCTO" in parse_estado_response
client.rs:674:25: delete match arm b"INFORMADOS" in parse_estado_response
client.rs:678:25: delete match arm b"NUM_ATENCION" in parse_estado_response
client.rs:677:25: delete match arm b"REPAROS" in parse_estado_response
client.rs:670:38: replace match guard estado.is_empty() with true in parse_estado_response
client.rs:671:37: replace match guard glosa.is_empty() with true in parse_estado_response
client.rs:738:14: replace == with != in classify_estado
client.rs:742:26: replace > with >= in classify_estado
client.rs:752:9: replace || with && in classify_estado
client.rs:751:9: replace || with && in classify_estado
client.rs:750:9: replace || with && in classify_estado
client.rs:749:18: replace == with != in classify_estado
client.rs:750:18: replace == with != in classify_estado
client.rs:751:18: replace == with != in classify_estado
client.rs:762:9: replace || with && in classify_estado
client.rs:761:9: replace || with && in classify_estado
client.rs:760:9: replace || with && in classify_estado
client.rs:759:9: replace || with && in classify_estado
client.rs:758:9: replace || with && in classify_estado
client.rs:757:14: replace == with != in classify_estado
client.rs:758:18: replace == with != in classify_estado
client.rs:759:18: replace == with != in classify_estado
client.rs:760:18: replace == with != in classify_estado
client.rs:761:18: replace == with != in classify_estado
client.rs:774:9: replace || with && in classify_estado
client.rs:773:9: replace || with && in classify_estado
client.rs:772:9: replace || with && in classify_estado
client.rs:771:9: replace || with && in classify_estado
client.rs:770:9: replace || with && in classify_estado
client.rs:769:9: replace || with && in classify_estado
client.rs:768:9: replace || with && in classify_estado
client.rs:767:14: replace == with != in classify_estado
client.rs:768:18: replace == with != in classify_estado
client.rs:769:18: replace == with != in classify_estado
client.rs:770:18: replace == with != in classify_estado
client.rs:774:27: replace > with == in classify_estado
client.rs:774:27: replace > with < in classify_estado
client.rs:774:27: replace > with >= in classify_estado
client.rs:779:22: replace > with == in classify_estado
client.rs:779:22: replace > with < in classify_estado
client.rs:779:22: replace > with >= in classify_estado
```

## Reporte

### Resumen
- 18 pruebas nuevas en `#[cfg(test)] mod tests` de `crates/sii/src/client.rs`, escritas desde la clasificación de
  `.ai-context/public-api.md` (ADR-04) y no desde el código:
  - `classify_estado` vía `parse_estado_response`: `EPR` con cada combinación de contadores; `REC`, `PRD`, `PDR`,
    `-11` y "PROCESO" siempre `EnProceso` aunque traigan contadores; `SOK`, `CRT`, `FOK`, `0`, `00` y "ACEPTAD"
    `Aceptado`; `RCT`, `RFR`, `RSC`, `RCH`, otros `R*`/`-*` y "RECHAZ" `Rechazado` aunque traigan aceptados;
    código desconocido según contadores (un rechazado nunca se informa como aceptado). Mayúsculas/minúsculas.
  - Respuesta de estado: todos los campos leídos, campos ausentes y contadores mal formados como `None`, el primer
    `ESTADO`/`GLOSA` gana, texto tras una etiqueta de cierre ignorado, XML mal formado o truncado como `Error::Xml`.
  - Respuesta de subida: `STATUS` 0/00 con y sin `TRACKID`, primer `DETAIL`/`ERROR`/`GLOSA` como glosa, texto tras
    cierre ignorado, XML mal formado o truncado como `Error::Xml`.
  - `EstadoEnvio::is_en_proceso`, `ResultadoUpload::is_rechazado` y `TrackId::as_ref` con asserts en ambos sentidos.
- Sin cambios en código de producto: ninguna prueba encontró un defecto.

### Mutación (`cargo mutants --workspace --all-features -f crates/sii/src/client.rs`, cargo-mutants 27.1.0)
- Antes (QA-01): 53,2 %. Después: 134 mutantes, 106 detectados, 2 tiempo agotado, 3 sobreviven, 23 no compilan.
  Puntaje 95,5 % (106/111 viables; 97,3 % si se cuentan los tiempos agotados como detectados).
- Tiempo agotado (detectados por cuelgue, no por assert): `client.rs:612` y `:684`, borrar el brazo
  `Ok(Event::Eof)` deja el bucle de lectura sin salida.
- Sobrevivientes, equivalentes: `client.rs:768:9`, `:769:9`, `:770:9` (`||` → `&&` antes de `"RFR"`, `"RSC"`,
  `"RCH"`). Esos tres códigos empiezan con `R`, así que la condición `upper.starts_with('R')` de la misma cadena los
  clasifica igual como `Rechazado`; ningún valor de entrada distingue el mutante.

### Archivos
- `crates/sii/src/client.rs` (solo el módulo de pruebas)
- `tasks/test/task-01-cliente-estado-y-upload.md` (estado y reporte)

### Resultado real de cada comando de AGENTS.md §8
```
cargo fmt --all --check                                             -> sin salida (ok)
cargo clippy --workspace --all-targets --all-features -- -D warnings -> Finished, 0 warnings
cargo clippy -p sii --no-default-features -- -D warnings            -> Finished, 0 warnings
cargo test --workspace --all-features                               -> 185 passed, 0 failed, 0 ignored
RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps --all-features -> Generated target/doc/sii/index.html
```

### Decisiones
- Las pruebas van en el módulo de pruebas de `client.rs` porque `parse_estado_response`, `parse_upload_response` y
  `classify_estado` son privadas, igual que las pruebas existentes; la API pública no cambia.
- Para un código desconocido se fija el comportamiento conservador: cualquier rechazado ⇒ `Rechazado`.
- No se actualizan las cifras del informe de pruebas (`docs/informes/informe-pruebas/`): no cambia comportamiento y
  la corrida completa la repite el workflow `quality.yml`.

### Pendientes
- Ninguno.
