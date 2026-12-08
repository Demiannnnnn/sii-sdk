# TASK-HDOC-03: Informe legal e informe de seguridad

| Atributo | Detalle |
|:--|:--|
| **ID** | `HDOC-03` |
| **Estado** | ✅ (2026-12-07, Claude; cuota de agy agotada) |
| **Depende de** | HDOC-01 |
| **Rama** | `dev/hdoc-03` |
| **Prioridad** | P1 |

## 1. Contexto

Decisión del dueño (2026-11-22): `docs/` es documentación **para humanos** (técnica, legal, operativa), en
formatos PNG/SVG (diagramas) y LaTeX con su PDF y DOCX ya compilados. Sigue al pie de la letra
`.ai-context/docs-standard.md` (estándar común del ecosistema). El kit común (clase LaTeX, estilo PlantUML,
plantilla DOCX, `build-docs.sh`) está en `/Users/demian/Documents/Github/_sii/docs-kit/kit/`.
Herramientas: `plantuml` en `/Users/demian/Documents/Github/_sii/orch/bin/plantuml`, `tectonic`, `pandoc`, `dot`.

Repositorio: `sii-sdk` (tipo: lib; API HTTP: no; interfaz de usuario: no).

## 2. Requerimientos

- **RF-01:** `docs/informes/informe-legal/informe-legal.tex` (+ PDF + DOCX): marco normativo chileno aplicable al
  dominio de este repositorio, ley por ley (artículos, obligación, cómo la cumple el software con referencia a
  módulo/archivo, evidencia, brechas y riesgos) y matriz de cumplimiento, según §3 del estándar. Incluye
  protección de datos (Ley 19.628 y Ley 21.719 con su vigencia), ciberseguridad (Ley 21.663) y las normas
  específicas del dominio. Usa `.ai-context/constraints.md`, `docs/md/` (incl. textos legales existentes) y
  la carpeta `legal/` si existe. Aviso visible: no constituye asesoría legal; requiere validación de abogado.
- **RF-02:** `docs/informes/informe-seguridad/informe-seguridad.tex` (+ PDF + DOCX): STRIDE, activos,
  superficies, controles implementados con referencia a IDs `SEC-*`/equivalentes y al código, cifrado,
  secretos, auditoría, respuesta a incidentes, brechas.

## 3. Reglas

- **Nada inventado:** versiones, rutas, tablas, endpoints, variables y cantidades de tests se obtienen leyendo el
  repositorio (Cargo.toml/package.json, migraciones, código, CI, `.env.example`, `tasks/`). Lo no implementado se
  declara "planificado (TASK-XXX)". Cifras legales (tasas, topes, plazos) con fuente y fecha.
- No cambies código de producto (salvo lo que pida explícitamente esta tarea). No borres contenido: mover sí.
- Corre `docs/build-docs.sh` y `docs/build-docs.sh --check`; se commitean los PNG/SVG; los PDF/DOCX se generan localmente para revisarlos y NO se versionan (los publica `.github/workflows/docs.yml` en la release `docs-latest`, DOCOPS-01).
- Revisa visualmente al menos la primera y una página interior de cada PDF (convierte a PNG si necesitas mirar)
  para detectar texto desbordado, figuras ilegibles o caracteres rotos; corrige antes de commitear.

## 4. Criterios de aceptación

- [ ] Ambos informes compilados; cada afirmación de cumplimiento apunta a código, test o documento.
- [ ] Brechas declaradas honestamente.
- [ ] `docs/build-docs.sh --check` pasa; verificación de AGENTS.md sin regresiones.
- [ ] Reporte con la salida real de los comandos y la lista de archivos generados (con número de páginas de cada PDF).

## Reporte

- `docs/informes/informe-legal/informe-legal.tex`: rol jurídico del SDK (herramienta del integrador; sans-IO como
  límite), DL 825 (arts. 14, 52–54; Leyes 19.888, 20.727, 21.210), Res. Ex. SII 45/2003, libros IECV, Ley 19.983
  (no implementada), Código Tributario, Ley 19.799, Leyes 19.628/21.719 (vigencia desde diciembre de 2026, a
  confirmar), Ley 21.663, licencias (LEG-01). Matriz de cumplimiento de 14 filas y 6 brechas. Aviso legal estándar.
- `docs/informes/informe-seguridad/informe-seguridad.tex`: activos (llaves de CAF y certificado, contraseña PKCS#12,
  token, DTE, llave pública del SII), superficies, STRIDE con 11 amenazas y su control (ID + archivo + prueba),
  controles de código/cripto/secretos/pruebas, auditoría, respuesta a incidentes y 8 brechas.
- Todo verificado en el código: `Debug` redactado (`caf.rs`, `cert_loader.rs`, `auth.rs` con `[REDACTED]`),
  `SII_CERT_PASSWORD` (`commands/cert.rs`), `Ambiente` sin default, timeout de 30 s (`transport.rs`),
  `SimError::NonLoopbackAddress`, `.gitignore`, lints `forbid/deny` del workspace, 152 `#[test]` (128/19/5).
- **Hallazgos para tareas futuras:** sin `cargo audit`/`cargo deny`/`gitleaks` en CI; `rsa 0.9.10` con aviso
  RUSTSEC-2023-0071 por confirmar; `SEC-04` citado en `codes.rs` y ausente de `constraints.md` (agregado en esta rama); feature `tracing`
  vacía; sin `SECURITY.md`; Res. 80/2014 y 74/2020 citadas en el README sin verificar.
- `bash docs/build-docs.sh` → 4 generados; `--check` OK. PDF: informe-legal 10 páginas, informe-seguridad 8
  (revisadas portada y páginas interiores). PDF/DOCX no versionados (DOCOPS-01).
