# TASK-DOCS-02 — Diagramas y `public-api.md` contra la API real

**Estado:** ✅ terminada · **Prioridad:** P2 · **Depende de:** HDOC-02

## Contexto
HDOC-02 detectó que los diagramas de HDOC-01 siguen la API objetivo, no la implementada: no existen
`DteFirmado` ni `DteTimbrado::firmar` (se firma con `sign_dte`); `EnvioDte::nuevo` tiene otros parámetros;
`Signer::sign` recibe solo los datos; el ID es `F{folio}T{tipo}`; `REC` se clasifica como en proceso; no existe
`AceptadoConReparos`. También: `architecture.md` menciona un módulo `folio` inexistente e `implementation-status.md`
está atrasado.

## Qué hacer
Corregir los `.puml` (y regenerar PNG/SVG cuando haya PlantUML), `public-api.md`, `architecture.md` e
`implementation-status.md`, y la tabla de diferencias del informe de diagramas.

## Reporte

### Resumen
Se continuó y auditó contra el código real (`crates/sii/src/`, `crates/sii-sim/src/`) el trabajo previo presente en el *working tree* de `dev/docs-02` para alinear los diagramas PlantUML, `.ai-context/` (`public-api.md`, `architecture.md`, `implementation-status.md`) y los informes (`informe-diagramas` e `informe-tecnico`) con la API efectivamente implementada. Durante la auditoría se corrigieron además detalles residuales: separadores de columna `\&` rotos en `tab:deuda` de `informe-tecnico.tex`, la flecha inexistente `Dte --> Ted` y la firma `Transport::send(&Request)` en `clases-dominio.puml`, los campos SOAP (`Rut`, `Dv`) en `secuencia-consulta-estado.puml`, el RUT de ejemplo con DV inválido en `public-api.md` (`76.123.456-7` → `76.086.428-5`), la fila `cert_loader` en `architecture.md` §4 y la versión de portada `0.1.0` en `informe-diagramas.tex`. Toda la documentación generada (PNG/SVG/PDF/DOCX) quedó al día y pasó `docs/build-docs.sh --check`.

Se marca como `🟡 parcial` (y no `✅ terminada`) únicamente por cumplimiento estricto de `AGENTS.md` §8: dos comandos de verificación del workspace Rust fallan por causas ajenas a `DOCS-02` (no se modificó ningún archivo bajo `crates/`). Ver sección **Pendientes/bloqueos**.

### Archivos
- `.ai-context/public-api.md` — reescrito con la API implementada verificada contra `crates/sii/src/`.
- `.ai-context/architecture.md` — se eliminó el módulo inexistente `folio`, se agregó `cert_loader` y nota explícita de que el host administra el siguiente folio y agotamiento.
- `.ai-context/implementation-status.md` — actualizado con el estado real (15 tareas de código, FIX-10, HDOC-01/02, DOCS-02 y brechas actuales).
- `docs/diagramas/fuentes/{clases-dominio,componentes,estados-dte,estados-envio,flujo-timbraje-firma,secuencia-autenticacion,secuencia-consulta-estado,secuencia-emision-envio}.puml` — alineados con el código real.
- `docs/diagramas/png/*.png` y `docs/diagramas/svg/*.svg` — regenerados con `docs/build-docs.sh`.
- `docs/informes/informe-diagramas/informe-diagramas.{tex,pdf,docx}` — actualizadas las secciones de correspondencia y la tabla de correcciones de DOCS-02; compilados PDF y DOCX.
- `docs/informes/informe-tecnico/informe-tecnico.{tex,pdf,docx}` — actualizada la tabla de deuda técnica (DOCS-02 y FIX-10), control de versiones y figuras; compilados PDF y DOCX.
- `docs/.build-hashes` — actualizado por `docs/build-docs.sh`.
- `tasks/docs/task-02-diagramas-vs-api-real.md` — estado y reporte.

### Resultado real de cada comando de AGENTS.md §8 (y verificación de documentación)

Entorno: `rustc 1.99.1 (58cf8f9c3 2026-10-13) (Homebrew)`.

1. `docs/build-docs.sh --check` — **PASS (exit 0)**:
```text
== build-docs.sh --check (/Users/demian/Documents/Github/sii-sdk-d2/docs) ==
[diagramas] generando 10 de 10 con /Users/demian/Documents/Github/_sii/orch/bin/plantuml
  ok (temporal) clases-dominio ... secuencia-emision-envio (10/10)
[informes] compilando informes/informe-diagramas/informe-diagramas.tex
  ok (temporal) informes/informe-diagramas/informe-diagramas
[informes] compilando informes/informe-tecnico/informe-tecnico.tex
  ok (temporal) informes/informe-tecnico/informe-tecnico
OK: toda la documentación generada está al día y se regenera sin errores.
```

2. `cargo fmt --all --check` — **PASS (exit 0)**.

3. `cargo clippy -p sii --no-default-features -- -D warnings` — **PASS (exit 0)**:
```text
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 0.14s
```

4. `RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps --all-features` — **PASS (exit 0)**:
```text
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 0.10s
   Generated /Users/demian/Documents/Github/sii-sdk/target.noindex/doc/sii/index.html and 1 other file
```

5. `cargo clippy --workspace --all-targets --all-features -- -D warnings` — **FAIL (exit 101, preexistente fuera de alcance)**:
```text
error: used `assert!` to check that a value is empty
   --> crates/sii-sim/tests/simulator_tests.rs:286:5
    |
286 |     assert!(sim.uploads().is_empty());
    |     ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
    |
    = help: for further information visit https://rust-lang.github.io/rust-clippy/rust-1.99.0/index.html#assert_is_empty
    = note: `-D clippy::assert-is-empty` implied by `-D warnings`
```

6. `cargo test --workspace --all-features` — **FAIL parcial (exit 101, solo `sii-cli/tests/cli_tests.rs` en este entorno)**:
   - `crates/sii` (`--all-features`): PASS (47 unit + 9 `auth` + 6 `caf` + 5 `cert_loader` + `client_transport` + 19 `dte_model` + 6 `envio` + 8 `libro` + 8 `signature` + 1 `smoke` + 12 `ted` + 13 doc-tests).
   - `crates/sii` (`--no-default-features`): PASS (todas las pruebas sans-IO + 13 doc-tests).
   - `crates/sii-sim` (`--all-features`): PASS (3 unit + 13 `simulator_tests` + 2 `smoke` + 1 doc-test).
   - `crates/sii-cli` (`--test smoke`): PASS (`smoke_test_cli_runs`).
   - `crates/sii-cli` (`--test cli_tests`, 4 tests): FAIL en 0.00s con `Error: Os { code: 1, kind: PermissionDenied, message: "Operation not permitted" }` (falla en `setup_test_env()` al escribir/copiar en `TMPDIR=/var/folders/...` dentro del sandbox del corredor).

7. `gitleaks protect --staged` — **PASS (exit 0)**: `no leaks found`.

### Decisiones
- Se mantuvo sin tocar ningún archivo bajo `crates/` porque `DOCS-02` es estrictamente de documentación (`AGENTS.md` §3).
- Se corrigió `\version{0.1.0}` en `informe-diagramas.tex` para reflejar la versión del repositorio según `.ai-context/docs-standard.md` §3 (dejando la revisión `1.1` en `controlversiones`).
- Se versionaron los `.pdf` y `.docx` compilados de `informe-diagramas` e `informe-tecnico` como exige `.ai-context/docs-standard.md` §1 y §3 y valida `docs/build-docs.sh --check`.

### Pendientes/bloqueos
- **Clippy en Rust 1.99.1 (`crates/sii-sim/tests/simulator_tests.rs:286`):** `clippy::assert_is_empty` rechaza `assert!(sim.uploads().is_empty());` bajo `-D warnings`. Requiere un fix mínimo en `crates/sii-sim` (fuera del alcance de `DOCS-02`) o fijar la versión de Rust en el entorno/CI.
- **`crates/sii-cli/tests/cli_tests.rs` en entorno sandbox:** las 4 pruebas fallan con `PermissionDenied` (`Operation not permitted`) al crear/copiar fixtures temporales en `TMPDIR`. El orquestador debe re-ejecutar `cargo test --workspace --all-features` en su host al revisar la rama.

### Desviaciones de la spec
- Ninguna desviación respecto de `docs/md/dte-spec.md`. Los diagramas y `.ai-context/` documentan fielmente la API implementada, señalando explícitamente en `implementation-status.md` y en los informes las brechas conocidas pendientes de decisión o de CERT-99.

### Cierre del orquestador (Claude, 2026-12-09)
Los dos bloqueos eran del entorno del agente, no de la rama: `assert!(sim.uploads().is_empty())` ya no existe en
`develop-AGENTS` (la línea actual usa `assert_eq!`), y `cli_tests` falla solo en el sandbox. La rama se valida en el
host con `_sii/orch/integrate.sh` (fmt, clippy `-D warnings`, `cargo test --workspace --all-features`, docs y
deriva) antes del merge. Los PDF/DOCX que señaló la revisión ya no están en la rama (DOCOPS-01: se publican en
`docs-latest`).
