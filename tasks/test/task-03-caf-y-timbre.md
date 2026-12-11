# TASK-TEST-03 — Reforzar pruebas: Lectura del CAF y del timbre en `caf.rs` y `ted.rs`

**Estado:** ✅ terminada · **Depende de:** QA-01 · **Prioridad:** P1

## Por qué
La primera corrida de `cargo mutants` (QA-01, 2026-12-11) dejó 26 mutantes sobrevivientes en `crates/sii/src/caf.rs`, `crates/sii/src/ted.rs`.
Sobreviven mutantes en la validación de folios del CAF (rango de un solo folio), en el rechazo de algoritmos de firma no soportados (`verificar_firma`), en los accesores de la llave RSA y del bloque `DA`, y en los accesores del DD y del `FRMT` del timbre.

## Qué hacer
- CAF con rango de un folio (`D == H`) y CAF con algoritmo distinto de `SHA1withRSA`: el primero se acepta y el segundo falla.
- Asserts sobre los valores de `rsapk_m`, `rsapk_e`, `public_key_pem`, `raw_da`, `Dd::rsr`, `Dd::caf_xml` y `Ted::frmt` contra el fixture.
- Parseo de CAF y TED truncados (fin de documento antes de cerrar etiquetas) y `Debug` de `Ted` sin llaves.
- Volver a correr `cargo mutants` sobre `caf.rs`, `ted.rs` (ver `.github/workflows/quality.yml`) y dejar en el reporte
  los mutantes que siguen vivos con su justificación (equivalentes o sin efecto observable).

## Criterios de aceptación
- [x] Los mutantes de la lista quedan detectados o justificados como equivalentes en el reporte.
- [x] No cambia código de producto salvo que una prueba encuentre un defecto real (se reporta aparte).
- [x] Workspace verde según AGENTS.md §8.

## Mutantes sobrevivientes (QA-01, 2026-12-11)

```text
caf.rs:100:44: replace > with >= in Caf::parse
caf.rs:162:43: delete ! in Caf::verificar_firma
caf.rs:274:9: replace Caf::rsapk_m -> &str with ""
caf.rs:274:9: replace Caf::rsapk_m -> &str with "xyzzy"
caf.rs:281:9: replace Caf::rsapk_e -> &str with ""
caf.rs:281:9: replace Caf::rsapk_e -> &str with "xyzzy"
caf.rs:295:9: replace Caf::public_key_pem -> Option<&str> with Some("")
caf.rs:295:9: replace Caf::public_key_pem -> Option<&str> with Some("xyzzy")
caf.rs:302:9: replace Caf::raw_da -> &[u8] with Vec::leak(vec![0])
caf.rs:302:9: replace Caf::raw_da -> &[u8] with Vec::leak(vec![1])
caf.rs:501:9: delete field algoritmo from struct RawCafFields expression in parse_xml_fields
caf.rs:519:13: delete match arm Ok(Event::End(_)) in parse_xml_fields
caf.rs:525:13: delete match arm Ok(Event::CData(t)) in parse_xml_fields
caf.rs:529:13: delete match arm Err(e) in parse_xml_fields
caf.rs:511:43: replace == with != in parse_xml_fields
ted.rs:52:23: replace <= with > in push_escaped_xml
ted.rs:95:9: replace Dd::builder -> DdBuilder with Default::default()
ted.rs:223:9: replace Dd::rsr -> &str with ""
ted.rs:223:9: replace Dd::rsr -> &str with "xyzzy"
ted.rs:244:9: replace Dd::caf_xml -> &[u8] with Vec::leak(Vec::new())
ted.rs:244:9: replace Dd::caf_xml -> &[u8] with Vec::leak(vec![0])
ted.rs:244:9: replace Dd::caf_xml -> &[u8] with Vec::leak(vec![1])
ted.rs:491:9: replace Ted::frmt -> &str with "xyzzy"
ted.rs:537:9: replace <impl std::fmt::Debug for Ted>::fmt -> std::fmt::Result with Ok(Default::default())
ted.rs:604:13: delete match arm Err(e) in parse_ted_fields
ted.rs:595:21: delete match arm b"RSR" in parse_ted_fields
```

## Reporte

### Resumen
- 10 pruebas nuevas de integración, sobre la API pública y los fixtures `caf-33.xml`, `sii-test-pubkey.pub` y
  `ted-33.xml` (variantes armadas en memoria, sin editar fixtures):
  - `crates/sii/tests/caf.rs`: CAF de un solo folio (`D == H`) aceptado, `D > H` y `D = 0` rechazados;
    `algoritmo="SHA256withRSA"` rechazado por `verificar_firma` aunque la firma sea válida, `sha1withrsa` aceptado,
    `FRMA` sin atributo ⇒ `SHA1withRSA`; `rsapk_m`, `rsapk_e`, `public_key_pem` (y que es la misma llave) y `raw_da`
    exactos contra el fixture; texto en CDATA, texto suelto tras un cierre ignorado; XML mal formado ⇒
    `Error::Xml`, truncado o vacío ⇒ error.
  - `crates/sii/tests/ted.rs`: `Dd::rsr`, `Dd::caf_xml`, `Ted::frmt` y `Ted::raw_dd` exactos contra el fixture;
    `Debug` de `Ted` con el timbre y sin llaves; `DD` en ISO-8859-1 (Ñ y é como un byte, `&`, `<`, `>` escapados);
    TED mal formado ⇒ `Error::Xml`, truncado o vacío ⇒ error.
- Sin cambios en código de producto: ninguna prueba encontró un defecto.

### Mutación (`cargo mutants --workspace --all-features -f caf.rs -f ted.rs`, cargo-mutants 27.1.0)
- `caf.rs`: antes 82,4 %, después 98,9 % (90 detectados, 1 tiempo agotado, 0 sobreviven, 8 no compilan).
- `ted.rs`: antes 78,2 %, después 96,4 % (53 detectados, 1 tiempo agotado, 1 sobrevive, 15 no compilan).
- Tiempo agotado (detectados por cuelgue): `caf.rs:528` y `ted.rs:603`, borrar `Ok(Event::Eof)` deja el bucle sin
  salida.
- Sobreviviente equivalente: `ted.rs:95:9` (`Dd::builder` → `Default::default()`). `DdBuilder::new()` es
  `Self::default()`, así que ambos devuelven el mismo builder vacío.

### Archivos
- `crates/sii/tests/caf.rs`, `crates/sii/tests/ted.rs`
- `tasks/test/task-03-caf-y-timbre.md` (estado y reporte)

### Resultado real de cada comando de AGENTS.md §8
```
cargo fmt --all --check                                             -> sin salida (ok)
cargo clippy --workspace --all-targets --all-features -- -D warnings -> Finished, 0 warnings
cargo clippy -p sii --no-default-features -- -D warnings            -> Finished, 0 warnings
cargo test --workspace --all-features                               -> 206 passed, 0 failed, 0 ignored
RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps --all-features -> Generated target/doc/sii/index.html
```

### Decisiones
- Pruebas de integración (`tests/`) y no unitarias: todo lo que se verifica es API pública.
- Observación, sin prueba ni cambio: `push_escaped_xml` escribe en UTF-8 los caracteres fuera de Latin-1 (por
  ejemplo `€`) dentro de un `DD` que se firma como ISO-8859-1. La especificación no dice qué hacer con ellos; queda
  para decisión del dueño (reemplazar, rechazar o dejar como está).

### Pendientes
- Ninguno.
