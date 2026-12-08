# TASK-QA-01 — Cobertura de líneas y pruebas de mutación

**Estado:** ⬜ pendiente · **Depende de:** — · **Prioridad:** P2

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
- [ ] El workflow corre a mano y deja los dos artefactos.
- [ ] El informe de pruebas muestra las cifras reales de la primera corrida.
- [ ] No cambia código de producto ni pruebas existentes.

## Reporte
