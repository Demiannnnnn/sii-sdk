# TASK-HDOC-04: Despliegue/integración, pruebas

| Atributo | Detalle |
|:--|:--|
| **ID** | `HDOC-04` |
| **Estado** | ✅ (2026-12-07, Claude; cuota de agy agotada) |
| **Depende de** | HDOC-01 |
| **Rama** | `dev/hdoc-04` |
| **Prioridad** | P1 |

## 1. Contexto

Decisión del dueño (2026-11-22): `docs/` es documentación **para humanos** (técnica, legal, operativa), en
formatos PNG/SVG (diagramas) y LaTeX con su PDF y DOCX ya compilados. Sigue al pie de la letra
`.ai-context/docs-standard.md` (estándar común del ecosistema). El kit común (clase LaTeX, estilo PlantUML,
plantilla DOCX, `build-docs.sh`) está en `/Users/demian/Documents/Github/_sii/docs-kit/kit/`.
Herramientas: `plantuml` en `/Users/demian/Documents/Github/_sii/orch/bin/plantuml`, `tectonic`, `pandoc`, `dot`.

Repositorio: `sii-sdk` (tipo: lib; API HTTP: no; interfaz de usuario: no).

## 2. Requerimientos

- **RF-01:** `docs/informes/guia-integracion/` (.tex+.pdf+.docx) según §3 (instalación, ejemplos completos, API pública, errores, versionado, publicación).
- **RF-02:** `docs/informes/informe-pruebas/` (.tex+.pdf+.docx): estrategia, suites, cobertura por módulo, casos críticos, CI y resultados REALES (corre las suites y pega cifras reales).

## 3. Reglas

- **Nada inventado:** versiones, rutas, tablas, endpoints, variables y cantidades de tests se obtienen leyendo el
  repositorio (Cargo.toml/package.json, migraciones, código, CI, `.env.example`, `tasks/`). Lo no implementado se
  declara "planificado (TASK-XXX)". Cifras legales (tasas, topes, plazos) con fuente y fecha.
- No cambies código de producto (salvo lo que pida explícitamente esta tarea). No borres contenido: mover sí.
- Corre `docs/build-docs.sh` y `docs/build-docs.sh --check`; se commitean los PNG/SVG; los PDF/DOCX se generan localmente para revisarlos y NO se versionan (los publica `.github/workflows/docs.yml` en la release `docs-latest`, DOCOPS-01).
- Revisa visualmente al menos la primera y una página interior de cada PDF (convierte a PNG si necesitas mirar)
  para detectar texto desbordado, figuras ilegibles o caracteres rotos; corrige antes de commitear.

## 4. Criterios de aceptación

- [x] Documentos compilados en PDF y DOCX (localmente) y enlazados desde la tabla Documentación del README a `releases/download/docs-latest/`.
- [x] `docs/build-docs.sh --check` pasa; verificación de AGENTS.md sin regresiones.
- [x] Reporte con la salida real de los comandos y la lista de archivos generados (con número de páginas de cada PDF).

## Reporte

- `docs/informes/guia-integracion/` (9 páginas): crates, instalación (git; crates.io la publica el dueño),
  features, conceptos (ADR-02/04/07, SEC-04), flujo, **ejemplo completo compilado** contra `crates/sii`
  (features `http`+`pkcs12`, proyecto aparte en el scratchpad, `cargo build` sin errores ni avisos), simulador
  en memoria y HTTP, CLI, tabla de las 15 variantes de `sii::Error`, versionado y publicación.
- `docs/informes/informe-pruebas/` (7 páginas): estrategia, resultados reales por suite, cobertura por módulo
  (conteo de pruebas; sin herramienta de líneas), casos críticos con nombres de prueba, CI y brechas.
- `cargo test --workspace --all-features --no-fail-fast` (macOS): **165 pasan** (sii 47+81 + 13 doc-tests;
  sii-sim 3+13+2 + 1 doc-test; sii-cli 4+1). En la primera corrida local `cli_tests` falló 0/4 con `NotFound`
  porque se reutilizó un binario compilado en el checkout temporal de `integrate.sh` (target compartido; ruta
  `CARGO_MANIFEST_DIR` de `/private/tmp/v-*`). Recompilado con `-p sii-cli`: 4/4. El gate contó 165.
- `bash docs/build-docs.sh` → 4 generados; `--check` OK. PDF/DOCX no versionados (DOCOPS-01). Revisadas
  portada y páginas interiores.
- **Hallazgos → tareas nuevas:** CI Windows rojo desde 2026-12-04 por fixtures a CRLF → **FIX-11**
  (`.gitattributes`); sin cobertura ni mutación → **QA-01**; brechas de HDOC-03 (audit/deny/gitleaks,
  RUSTSEC-2023-0071, `SECURITY.md`, feature `tracing` vacía) → **SEC-01**.
- README §9: el ejemplo de envío usaba `obtener_token(signer)` (un argumento); corregido a `(signer, cert)`.
