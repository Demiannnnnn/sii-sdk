# TASK-QA-01 — Cobertura de líneas y pruebas de mutación

**Estado:** ✅ terminada · **Depende de:** — · **Prioridad:** P2

## Por qué
El informe de pruebas (HDOC-04, 2026-12-07) registra 165 pruebas, pero sin medición de cobertura ni de mutación.
No se sabe qué ramas del timbre, la firma y el cliente quedan sin ejercitar, ni si los asserts detectan cambios
en la lógica (pruebas escritas por la misma IA que el código).

## Qué hacer
- `.github/workflows/quality.yml` solo con `workflow_dispatch`:
  - `cargo llvm-cov --workspace --all-features --lcov`, con el resumen por archivo como artefacto.
  - `cargo mutants --workspace --all-features` sobre `crates/sii/src/{ted,signature,caf,types,client}.rs`, con
    el informe como artefacto.
- Documentar cómo correrlo y las cifras de la primera corrida en `docs/informes/informe-pruebas/` (cobertura por
  módulo y mutantes sobrevivientes).
- Mutantes sobrevivientes en lógica crítica: abrir una tarea `TEST-*` por grupo, sin corregir en esta tarea.

## Criterios de aceptación
- [ ] El workflow corre a mano y deja los dos artefactos. *(definido; ver Pendientes)*
- [x] El informe de pruebas muestra las cifras reales de la primera corrida.
- [x] No cambia código de producto ni pruebas existentes.

## Reporte

### Resumen
- `.github/workflows/quality.yml`, solo `workflow_dispatch`, con dos jobs:
  - `coverage`: `cargo llvm-cov --workspace --all-features --lcov` y `cargo llvm-cov report --summary-only`;
    artefacto `coverage` (`lcov.info` + `summary.txt`) y resumen en la página del run.
  - `mutants`: `cargo mutants --workspace --all-features` sobre `crates/sii/src/{ted,signature,caf,types,client}.rs`;
    artefacto `mutants` (`mutants.out/`). Los códigos 2 (sobrevivientes) y 3 (tiempo agotado) no hacen fallar el job.
- Primera corrida (local, 2026-12-11, Linux, Rust 1.97.0, cargo-llvm-cov 0.9.4, cargo-mutants 27.1.0, base `e37f53e`):
  - Cobertura de líneas: workspace 75,5 % (7.782 líneas, 1.909 sin ejecutar); `sii` 78,7 %, `sii-sim` 77,2 %, `sii-cli` 56,7 %.
  - Mutación: 582 mutantes, 366 detectados, 134 sobreviven, 7 tiempo agotado, 75 no compilan. Puntaje 72,2 %
    (366/507 viables). Por archivo: signature 84,4 %, caf 82,4 %, ted 78,2 %, types 66,4 %, client 53,2 %.
- Informe de pruebas (`docs/informes/informe-pruebas/informe-pruebas.tex`, v1.2): sección nueva con cómo correrlo y
  las cifras; resumen, CI, brechas y glosario actualizados.
- Sobrevivientes agrupados en cuatro tareas nuevas, sin corregirlos aquí: TEST-01 (`client.rs`, 50), TEST-02
  (`signature.rs`, 19), TEST-03 (`caf.rs` + `ted.rs`, 26), TEST-04 (`types.rs`, 39), en `tasks/test/`.

### Archivos
- `.github/workflows/quality.yml` (nuevo)
- `.gitignore` (ignora `mutants.out/`, `mutants.out.old/`, `lcov.info`)
- `docs/informes/informe-pruebas/informe-pruebas.tex`
- `tasks/test/task-01-cliente-estado-y-upload.md`, `task-02-firma-c14n.md`, `task-03-caf-y-timbre.md`,
  `task-04-tipos-rut-monto.md` (nuevos)
- `tasks/qa/task-01-cobertura-mutacion.md` (estado y reporte)

### Resultado real de cada comando de AGENTS.md §8
```
cargo fmt --all --check                                             -> sin salida (ok)
cargo clippy --workspace --all-targets --all-features -- -D warnings -> Finished, 0 warnings
cargo clippy -p sii --no-default-features -- -D warnings            -> Finished, 0 warnings
cargo test --workspace --all-features                               -> 167 passed, 0 failed, 0 ignored
RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps --all-features -> Generated target/doc/sii/index.html
```
`docs/build-docs.sh --check` no se pudo correr: el entorno no tiene acceso a la red de paquetes de tectonic ni
PlantUML. El `.tex` se procesa sin errores con pandoc; `docs.yml` compila el PDF al integrar en `develop-AGENTS`.

### Decisiones
- La mutación compila las dependencias con `opt-level=3` vía `--cargo-arg='--config=profile.dev.package."*".opt-level=3'`
  (sin tocar `Cargo.toml`): la generación de llaves RSA de las pruebas sin optimizar llevaba cada mutante a ~70 s
  de prueba; con dependencias optimizadas, ~4 s. La corrida completa tomó 21 min con 3 jobs. El crate mutado sigue en `dev`.
- El puntaje cuenta como viables los detectados, sobrevivientes y con tiempo agotado; los 7 con tiempo agotado
  (bucles sin fin en `compute_dv` y lectores XML sin `Eof`) se informan aparte.
- Herramientas instaladas solo en el entorno efímero del agente (fuera del repo), con autorización del orquestador;
  el workflow las instala con `taiki-e/install-action`.

### Pendientes/bloqueos
- El workflow no se ha corrido en GitHub: `workflow_dispatch` solo aparece cuando el archivo está en la rama por
  defecto (`main`). Queda para el dueño correrlo una vez y confirmar los dos artefactos.
- Agregar las filas TEST-01 a TEST-04 a `tasks/README.md` (archivo protegido; lo hace el orquestador).
- La mutación no cubre `dte`, `envio`, `libro`, `auth` ni `transport` (fuera del alcance de la tarea).

### Desviaciones de la spec
- Ninguna en el producto. Ningún sobreviviente indica un defecto real; muestran casos sin prueba.

