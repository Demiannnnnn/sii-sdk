# TASK-TEST-03 — Reforzar pruebas: Lectura del CAF y del timbre en `caf.rs` y `ted.rs`

**Estado:** ⬜ pendiente · **Depende de:** QA-01 · **Prioridad:** P1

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
- [ ] Los mutantes de la lista quedan detectados o justificados como equivalentes en el reporte.
- [ ] No cambia código de producto salvo que una prueba encuentre un defecto real (se reporta aparte).
- [ ] Workspace verde según AGENTS.md §8.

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
