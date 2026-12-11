# TASK-TEST-02 — Reforzar pruebas: Canonicalización C14N y extracción de llave en `signature.rs`

**Estado:** ⬜ pendiente · **Depende de:** QA-01 · **Prioridad:** P1

## Por qué
La primera corrida de `cargo mutants` (QA-01, 2026-12-11) dejó 19 mutantes sobrevivientes en `crates/sii/src/signature.rs`.
La firma XMLDSig depende de que la canonicalización produzca exactamente los bytes que el SII verifica. Mutantes que vacían `canonicalize` o alteran el escape y las etiquetas de apertura sobreviven, así que ninguna prueba compara la salida C14N con un valor esperado.

## Qué hacer
- Comparar `canonicalize` byte a byte con fixtures C14N (atributos ordenados, espacios de nombres, texto y atributos con caracteres a escapar).
- Pruebas de `extract_public_key_from_key_info` y `extract_documento_id` con XML incompleto o mal formado.
- Verificar que el `Debug` de `X509Certificate` redacte y no quede vacío (SEC-02).
- Volver a correr `cargo mutants` sobre `signature.rs` (ver `.github/workflows/quality.yml`) y dejar en el reporte
  los mutantes que siguen vivos con su justificación (equivalentes o sin efecto observable).

## Criterios de aceptación
- [ ] Los mutantes de la lista quedan detectados o justificados como equivalentes en el reporte.
- [ ] No cambia código de producto salvo que una prueba encuentre un defecto real (se reporta aparte).
- [ ] Workspace verde según AGENTS.md §8.

## Mutantes sobrevivientes (QA-01, 2026-12-11)

```text
signature.rs:106:9: replace <impl fmt::Debug for X509Certificate>::fmt -> fmt::Result with Ok(Default::default())
signature.rs:304:5: replace canonicalize -> Result<Vec<u8>> with Ok(vec![])
signature.rs:304:5: replace canonicalize -> Result<Vec<u8>> with Ok(vec![0])
signature.rs:304:5: replace canonicalize -> Result<Vec<u8>> with Ok(vec![1])
signature.rs:382:13: delete match arm Ok(Event::CData(ref t)) in canonicalize_node
signature.rs:389:13: delete match arm Err(e) in canonicalize_node
signature.rs:383:30: replace && with || in canonicalize_node
signature.rs:394:42: replace && with || in canonicalize_node
signature.rs:383:48: replace == with != in canonicalize_node
signature.rs:394:31: delete ! in canonicalize_node
signature.rs:524:27: replace || with && in write_c14n_start_tag
signature.rs:524:16: replace == with != in write_c14n_start_tag
signature.rs:533:48: replace == with != in write_c14n_start_tag
signature.rs:540:15: replace == with != in write_c14n_start_tag
signature.rs:542:22: replace == with != in write_c14n_start_tag
signature.rs:597:33: replace == with != in escape_c14n_text_into
signature.rs:826:13: delete match arm Ok(Event::Eof) in extract_documento_id
signature.rs:827:13: delete match arm Err(e) in extract_documento_id
signature.rs:1069:62: delete ! in extract_public_key_from_key_info
```

## Reporte
