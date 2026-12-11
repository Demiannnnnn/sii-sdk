# TASK-TEST-01 — Reforzar pruebas: Clasificación de estado y respuesta de subida en `client.rs`

**Estado:** ⬜ pendiente · **Depende de:** QA-01 · **Prioridad:** P1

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
- [ ] Los mutantes de la lista quedan detectados o justificados como equivalentes en el reporte.
- [ ] No cambia código de producto salvo que una prueba encuentre un defecto real (se reporta aparte).
- [ ] Workspace verde según AGENTS.md §8.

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
