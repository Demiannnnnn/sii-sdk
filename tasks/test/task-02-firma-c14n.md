# TASK-TEST-02 — Reforzar pruebas: Canonicalización C14N y extracción de llave en `signature.rs`

**Estado:** ✅ terminada · **Depende de:** QA-01 · **Prioridad:** P1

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
- [x] Los mutantes de la lista quedan detectados o justificados como equivalentes en el reporte.
- [x] No cambia código de producto salvo que una prueba encuentre un defecto real (se reporta aparte).
- [x] Workspace verde según AGENTS.md §8.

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

### Resumen
- 11 pruebas nuevas en `#[cfg(test)] mod tests` de `crates/sii/src/signature.rs`, escritas desde Canonical XML 1.0
  (W3C REC-xml-c14n-20010315) y SEC-02:
  - `canonicalize` comparado byte a byte: elementos vacíos como par inicio/fin, atributos ordenados, comentarios
    eliminados, CDATA como texto escapado; declaraciones de espacio de nombres antes de los atributos (`xmlns`
    primero, luego por prefijo); escape de texto (`&`, `<`, `>`, `&#xD;`, CRLF normalizado) y de atributos
    (`&`, `<`, `"`, `&#x9;`, `&#xA;`, `&#xD;`; `>` y `'` sin escapar).
  - `canonicalize_node`: CDATA solo dentro del elemento objetivo y fuera de la `Signature` envuelta; el espacio de
    nombres por defecto heredado se agrega solo a la raíz y no duplica uno propio; XML mal formado ⇒ `Error::Xml`,
    objetivo inexistente ⇒ `Error::Signature`.
  - `extract_documento_id` con ID, sin ID, sin `Documento`, vacío y XML mal formado.
  - `extract_public_key_from_key_info` con solo `X509Certificate` en base64 partido en líneas (usa
    `tests/fixtures/test-cert.txt`) y con `KeyInfo` incompleto o base64 inválido.
  - `Debug` de `X509Certificate` redacta (sin módulo) y no queda vacío (SEC-02).
- Sin cambios en código de producto: ninguna prueba encontró un defecto.

### Mutación (`cargo mutants --workspace --all-features -f crates/sii/src/signature.rs`, cargo-mutants 27.1.0)
- Antes (QA-01): 84,4 %. Después: 140 mutantes, 125 detectados, 2 tiempo agotado, 1 sobrevive, 12 no compilan.
  Puntaje 97,7 % (125/128 viables; 99,2 % si se cuentan los tiempos agotados como detectados).
- Tiempo agotado (detectados por cuelgue): `signature.rs:388` y `:826`, borrar el brazo `Ok(Event::Eof)` deja el
  bucle sin salida.
- Sobreviviente sin efecto observable en XML bien formado: `signature.rs:394:42` (`&&` → `||` en
  `target_id.is_some() && !capturing && out.is_empty()`). Solo cambia el resultado cuando no hay objetivo y la salida
  queda vacía, es decir, una entrada sin ningún elemento (vacía o solo prólogo/comentarios). Todo documento XML bien
  formado tiene un elemento raíz, así que la salida nunca está vacía; no se fija por prueba un comportamiento que la
  especificación C14N no define para entradas que no son documentos.

### Archivos
- `crates/sii/src/signature.rs` (solo el módulo de pruebas)
- `tasks/test/task-02-firma-c14n.md` (estado y reporte)

### Resultado real de cada comando de AGENTS.md §8
```
cargo fmt --all --check                                             -> sin salida (ok)
cargo clippy --workspace --all-targets --all-features -- -D warnings -> Finished, 0 warnings
cargo clippy -p sii --no-default-features -- -D warnings            -> Finished, 0 warnings
cargo test --workspace --all-features                               -> 196 passed, 0 failed, 0 ignored
RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps --all-features -> Generated target/doc/sii/index.html
```

### Decisiones
- Las pruebas van en el módulo de pruebas de `signature.rs` porque `extract_documento_id` y
  `extract_public_key_from_key_info` son privadas; la API pública no cambia.
- Los casos usan solo atributos sin prefijo y sin declaraciones redundantes en descendientes: el orden de atributos
  con prefijo y la eliminación de declaraciones superfluas de C14N no forman parte de esta tarea.

### Pendientes
- Ninguno.
