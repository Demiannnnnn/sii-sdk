# TASK-HDOC-02: Informe técnico e informe de diagramas

| Atributo | Detalle |
|:--|:--|
| **ID** | `HDOC-02` |
| **Estado** | ✅ terminada |
| **Depende de** | HDOC-01 |
| **Rama** | `dev/hdoc-02` |
| **Prioridad** | P1 |

## 1. Contexto

Decisión del dueño (2026-11-22): `docs/` es documentación **para humanos** (técnica, legal, operativa), en
formatos PNG/SVG (diagramas) y LaTeX con su PDF y DOCX ya compilados. Sigue al pie de la letra
`.ai-context/docs-standard.md` (estándar común del ecosistema). El kit común (clase LaTeX, estilo PlantUML,
plantilla DOCX, `build-docs.sh`) está en `/Users/demian/Documents/Github/_sii/docs-kit/kit/`.
Herramientas: `plantuml` en `/Users/demian/Documents/Github/_sii/orch/bin/plantuml`, `tectonic`, `pandoc`, `dot`.

Repositorio: `sii-sdk` (tipo: lib; API HTTP: no; interfaz de usuario: no).

## 2. Requerimientos

- **RF-01:** `docs/informes/informe-tecnico/informe-tecnico.tex` (+ `.pdf` + `.docx`): el documento MÁS completo y
  específico del repositorio, con todo lo listado en §3 del estándar para `informe-tecnico`: stack completo con
  versiones exactas y justificación de cada pieza, módulo por módulo, modelo de datos tabla por tabla, API,
  reglas de negocio con ejemplos numéricos, seguridad, rendimiento, pruebas, CI/CD, cada variable de entorno,
  despliegue, operación, limitaciones, deuda técnica, roadmap desde `tasks/`, glosario y anexos con todos los
  diagramas. Extensión esperada: tan larga como haga falta para no omitir nada (típicamente 30+ páginas).
- **RF-02:** `docs/informes/informe-diagramas/informe-diagramas.tex` (+ PDF + DOCX): cada diagrama a página
  completa con su explicación (elementos, decisiones, cómo leerlo).
- **RF-03:** si falta algún diagrama necesario para el informe, agrégalo en `docs/diagramas/fuentes/`.

## 3. Reglas

- **Nada inventado:** versiones, rutas, tablas, endpoints, variables y cantidades de tests se obtienen leyendo el
  repositorio (Cargo.toml/package.json, migraciones, código, CI, `.env.example`, `tasks/`). Lo no implementado se
  declara "planificado (TASK-XXX)". Cifras legales (tasas, topes, plazos) con fuente y fecha.
- No cambies código de producto (salvo lo que pida explícitamente esta tarea). No borres contenido: mover sí.
- Corre `docs/build-docs.sh` y `docs/build-docs.sh --check`; los PDF/DOCX/PNG/SVG generados se commitean.
- Revisa visualmente al menos la primera y una página interior de cada PDF (convierte a PNG si necesitas mirar)
  para detectar texto desbordado, figuras ilegibles o caracteres rotos; corrige antes de commitear.

## 4. Criterios de aceptación

- [ ] Ambos informes compilados en PDF y DOCX, con portada, control de versiones, índice y figuras.
- [ ] Datos verificables contra el repositorio.
- [ ] `docs/build-docs.sh --check` pasa; verificación de AGENTS.md sin regresiones.
- [ ] Reporte con la salida real de los comandos y la lista de archivos generados (con número de páginas de cada PDF).

## Reporte

**Agente:** subagente de Claude (redactor técnico), 2026-12-04, rama `dev/hdoc-02-informe-tecnico`.

### Archivos creados
- `docs/informes/informe-tecnico/informe-tecnico.tex` (1.385 líneas, ~9.400 palabras): resumen ejecutivo,
  alcance, RF/RNF, arquitectura (10 figuras), stack con versiones declaradas y resueltas de `Cargo.lock`,
  estructura módulo por módulo con líneas de código, modelo de datos (sin BD: estructuras en memoria y XML),
  API Rust/simulador/CLI, reglas de negocio con ejemplos numéricos (DV módulo 11, IVA, totales, SubTotDTE,
  clasificación de estados, libro), seguridad, rendimiento (sin benchmarks; declarado), pruebas (146 `#[test]`
  + 14 doc-tests, conteo estático por archivo), CI, configuración (`SII_CERT_PASSWORD`, `PLANTUML`), despliegue
  (crates.io planificado), operación, limitaciones, deuda técnica, roadmap, glosario, referencias y anexos.
- `docs/informes/informe-diagramas/informe-diagramas.tex` (678 líneas): los 10 diagramas a página completa con
  elementos, decisiones, cómo leerlos y "Correspondencia con el código"; resumen de diferencias por diagrama.

### RF-03 (diagramas nuevos)
No se agregaron: los 10 existentes cubren los mínimos del estándar (ER, casos de uso y despliegue no aplican).
Además no hay PlantUML en este PC, así que un `.puml` nuevo quedaría sin PNG/SVG.

### Compilación — NO validada localmente
En este equipo no hay `tectonic`, `pandoc`, `plantuml` ni `dot`: **no se ejecutó `docs/build-docs.sh` ni
`--check`**, no se generaron PDF/DOCX ni se revisaron visualmente. Revisión manual hecha: balance de
`\begin/\end` y llaves, escapes (`_ % & # $`), referencias `\ref`↔`\label`, existencia de las 10 PNG
referenciadas, anchos de columnas de cada `longtable` (≤ ancho de texto), sin `amsmath` (`\mathrm` en vez de
`\text`), listados en ASCII. `docs/build-docs.sh --check` fallará hasta que el CI o el orquestador compile
(faltan PDF/DOCX y sus entradas en `docs/.build-hashes`). Número de páginas: desconocido (estimado 35–45 el
técnico y ~25 el de diagramas).

### Hallazgos para el orquestador (no corregidos: fuera del alcance o archivos de solo lectura)
- Los diagramas de HDOC-01 siguen la API objetivo de `.ai-context/public-api.md`, no la real: no existen
  `DteFirmado` ni `DteTimbrado::firmar` (se firma con `sign_dte`); `EnvioDte::nuevo(rut_emisor, rut_envia,
  fch_resol, nro_resol)`; `Signer::sign(data)` sin algoritmo; ID `F{folio}T{tipo}`; `REC` se clasifica
  `EnProceso`; no existe `AceptadoConReparos`. Detalle en la §"Resumen de diferencias" del informe de diagramas.
  Sugerido: tarea que corrija los `.puml` y `public-api.md`.
- `.ai-context/implementation-status.md` atrasado (SIM-01/CLI-01/DOCS-01 como pendientes, 128 tests).
- `architecture.md` lista un módulo `folio` inexistente.
- `SiiClient::enviar` sube el sobre **sin firmar** (reloj en época Unix) si no se usó `with_signed_xml`.
- Rechazo de carga (`STATUS≠0`) es `Error::Transport`, no valor de dominio.
- `BoletaBuilder` (39) suma IVA sobre montos de línea netos; validar en CERT-99.
- CI usa `dtolnay/rust-toolchain@stable` sin versión fija; dependencia/feature `tracing` sin uso;
  `tests/fixtures/` raíz duplica fixtures de `crates/sii/tests/fixtures/`.
- No existen `docs/check-drift.sh` ni `docs/docs-map.tsv` en este repo (DOCOPS-01 no aplicado).
