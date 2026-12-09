# TASK-SEC-01 — Auditoría de dependencias, escaneo de secretos y SECURITY.md

**Estado:** ✅ terminada · **Depende de:** — · **Prioridad:** P1 (repositorio público)

## Por qué
El informe de seguridad (HDOC-03, 2026-12-07) encontró que el CI no corre `cargo audit`, `cargo deny` ni escaneo
de secretos. La dependencia `rsa` 0.9.x tiene el aviso RUSTSEC-2023-0071 (Marvin, canal lateral de tiempo), sin
confirmar si aplica a nuestro uso (solo firma PKCS#1 v1.5 con llave local). No existe `SECURITY.md`.

## Qué hacer
- CI (`ci.yml` o `security.yml`, con `push` a `develop-AGENTS` filtrado por `Cargo.lock` y semanal):
  - `cargo audit` (o `cargo deny check advisories`).
  - `cargo deny check licenses bans sources` con `deny.toml`. Licencias permitidas compatibles con
    `MIT OR Apache-2.0`.
  - `gitleaks` sobre el historial.
- RUSTSEC-2023-0071: documentar en `deny.toml` una excepción justificada (la firma ocurre en el equipo del
  emisor, sin oráculo remoto de descifrado) o reemplazar la dependencia si el análisis lo exige. Actualizar el
  informe de seguridad.
- `SECURITY.md`: versiones soportadas, canal privado de reporte (GitHub Security Advisories) y plazos.
- Feature `tracing` vacía: implementar trazas con la misma redacción que `Debug`, o quitarla antes de 1.0
  (decidir y documentar).

## Criterios de aceptación
- [ ] El CI falla ante un aviso nuevo sin excepción justificada.
- [ ] `SECURITY.md` existe y está enlazado desde el README.
- [ ] Informe de seguridad actualizado (brechas cerradas o con su justificación).

## Reporte

### Resumen
Se completaron todas las acciones de `TASK-SEC-01`:
1. **Workflow de seguridad en CI (`.github/workflows/security.yml`):** se ejecuta en `push` a `main`, `develop` y `develop-AGENTS` filtrado por `Cargo.lock`, `**/Cargo.toml`, `deny.toml`, `.gitleaksignore` y `.github/workflows/security.yml`, en `pull_request` sobre esos mismos archivos, en `workflow_dispatch` y semanalmente (`cron: '0 6 * * 1'`). Incluye:
   - `EmbarkStudios/cargo-deny-action@v2` ejecutando `cargo-deny --all-features --locked check advisories licenses bans sources` contra `deny.toml`.
   - `gitleaks` (`8.30.1`, binario fijado) ejecutando `gitleaks detect --source . --redact --no-banner --verbose` sobre el historial completo (`fetch-depth: 0`).
2. **Política `deny.toml` y análisis de `RUSTSEC-2023-0071`:**
   - Licencias permisivas permitidas compatibles con `MIT OR Apache-2.0` (`MIT`, `Apache-2.0`, `Apache-2.0 WITH LLVM-exception`, `BSD-2-Clause`, `BSD-3-Clause`, `ISC`, `Unicode-3.0`, `CDLA-Permissive-2.0`), verificadas contra `cargo metadata` sobre todas las dependencias resueltas en `Cargo.lock`.
   - Fuentes restringidas únicamente al registro oficial `crates.io` (`unknown-registry = "deny"`, `unknown-git = "deny"`), *wildcards* denegados (`wildcards = "deny"`) y crates *yanked* denegados (`yanked = "deny"`).
   - Se revisaron todos los usos de `rsa` (`0.9.10`) en `crates/sii/src/` (`caf.rs`, `ted.rs`, `signature.rs`, `cert_loader.rs`): el SDK nunca invoca descifrado RSA (`RsaPrivateKey::decrypt`); únicamente realiza firma local PKCS#1 v1.5 en el entorno del emisor y verificación con llave pública, sin oráculo remoto de descifrado. Se registró la excepción justificada para `RUSTSEC-2023-0071` en `deny.toml` y se actualizó el informe de seguridad.
3. **`.gitleaksignore` acotado:** durante el escaneo real con `gitleaks detect` sobre los commits existentes, el único hallazgo histórico fue el fixture CAF sintético de prueba `crates/sii/tests/fixtures/caf-33.xml` (commit `ef0fb40f`, `TASK-CAF-01`, ADR-05). Se agregó únicamente ese *fingerprint* exacto en `.gitleaksignore` para que el historial existente pase en verde sin debilitar la detección ante cualquier clave privada nueva.
4. **`SECURITY.md` y enlace en `README.md`:** se publicó la política de seguridad con versiones soportadas (`0.1.x`), canal privado de reporte mediante GitHub Security Advisories, plazos de respuesta (acuse ≤ 72 h, evaluación ≤ 7 días, parche ≤ 14 días crítico/alto y ≤ 30 días medio/bajo), alcance y riesgos documentados; enlazada desde `README.md` §15.
5. **Implementación de la feature `tracing` con lista blanca y pruebas de redacción (`SEC-02`):** se optó por implementar la feature opcional `tracing` (`dep:tracing`, fuera de `default` para preservar `API-01`), alineada con `.ai-context/architecture.md` §3, `.ai-context/conventions.md` §4 y `.ai-context/security-model.md` §2. Emite únicamente campos de alto nivel (`tipo_dte`, `folio`, rango CAF, `target_id`, `algorithm`, `valid`, `ambiente`, `rut_emisor`, `track_id`, `resultado`, `estado`) en `caf.rs`, `ted.rs`, `signature.rs`, `cert_loader.rs` y `client.rs`. Se agregó `crates/sii/tests/tracing_redaction.rs` (2 pruebas) verificando tanto la emisión de eventos como la ausencia de llaves privadas, semillas, tokens, XML firmado y datos del receptor.
6. **Documentación viva:** se actualizaron `informe-seguridad.tex`, `informe-pruebas.tex`, `informe-tecnico.tex` y `guia-integracion.tex`, compilando y verificando con `docs/build-docs.sh --check` y `docs/check-drift.sh develop-AGENTS HEAD`.

### Archivos
- Nuevos:
  - `.github/workflows/security.yml`
  - `deny.toml`
  - `.gitleaksignore`
  - `SECURITY.md`
  - `crates/sii/tests/tracing_redaction.rs`
- Modificados:
  - `Cargo.lock` (resolución de `tracing` 0.1.44 y sus dependencias transitivas `MIT` / `Apache-2.0 OR MIT`)
  - `crates/sii/Cargo.toml`
  - `crates/sii/src/caf.rs`
  - `crates/sii/src/cert_loader.rs`
  - `crates/sii/src/client.rs`
  - `crates/sii/src/signature.rs`
  - `crates/sii/src/ted.rs`
  - `README.md`
  - `docs/informes/informe-seguridad/informe-seguridad.tex`
  - `docs/informes/informe-pruebas/informe-pruebas.tex`
  - `docs/informes/informe-tecnico/informe-tecnico.tex`
  - `docs/informes/guia-integracion/guia-integracion.tex`
  - `tasks/sec/task-01-auditoria-dependencias.md`

### Resultado real de los comandos de verificación (AGENTS.md §8 y §9b)
- `cargo fmt --all --check`: **OK** (exit 0).
- `cargo clippy --workspace --all-targets --all-features -- -D warnings`: **OK** (exit 0, sin warnings).
- `cargo clippy -p sii --no-default-features -- -D warnings`: **OK** (exit 0, sin warnings).
- `cargo test --workspace --all-features`: **OK** (exit 0; 167 pruebas totales: 153 `#[test]` + 14 doc-tests; 0 fallidas, 0 ignoradas; incluye las 2 pruebas nuevas de `crates/sii/tests/tracing_redaction.rs`).
- `cargo test -p sii --no-default-features`: **OK** (exit 0; núcleo sans-IO pasa completo, 13 doc-tests + todas las unitarias e integración sin features).
- `RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps --all-features`: **OK** (exit 0; `Generated .../doc/sii/index.html and 1 other file`).
- `gitleaks detect --source . --redact --no-banner --verbose`: **OK** (exit 0; `70 commits scanned... no leaks found`).
- `ruby -ryaml -e 'YAML.load_file(".github/workflows/security.yml")'`: **OK** (`security.yml YAML OK`).
- `bash docs/build-docs.sh && bash docs/build-docs.sh --check`: **OK** (exit 0; 6 informes compilados a PDF/DOCX, 10 diagramas al día; `OK: toda la documentación generada está al día y se regenera sin errores.`).
- `bash docs/check-drift.sh develop-AGENTS HEAD`: **OK** (exit 0; `OK: documentación al día respecto de develop-AGEN..HEAD`).

### Decisiones
- **Implementar `tracing` en lugar de eliminarlo:** `tracing = "0.1"` ya estaba declarado en `[workspace.dependencies]`, en `.ai-context/architecture.md` §3, en `.ai-context/conventions.md` §4 y en `crates/sii/README.md`, y `.ai-context/security-model.md` §2 ya definía la política de eventos permitidos. Implementarlo detrás de la feature opcional `tracing` (`dep:tracing`) con un *subscriber* propio de pruebas (sin agregar `tracing-subscriber` fuera del stack permitido) cierra la brecha manteniendo `--no-default-features` libre de la dependencia.
- **`cargo deny check advisories licenses bans sources` como fuente única en `security.yml`:** cubre tanto avisos RustSec (equivalente a `cargo audit`) como licencias, *bans* y fuentes con la excepción de `RUSTSEC-2023-0071` centralizada en `deny.toml`.
- **`gitleaks` instalado desde release fijado (`8.30.1`) en vez de `gitleaks-action`:** evita requerimientos de licencia de organización (`GITLEAKS_LICENSE`) y funciona de forma reproducible igual que `docs.yml`.

### Pendientes / bloqueos
- **Nota de entorno local:** `cargo-audit` y `cargo-deny` no están instalados en el host local (y `AGENTS.md §7` prohíbe instalarlos vía `cargo install` o `brew`). Se validaron todas las licencias y fuentes de `Cargo.lock` mediante `cargo metadata` y la sintaxis v2 de `deny.toml`; la ejecución efectiva de `cargo-deny` ocurrirá en GitHub Actions al integrar `security.yml` (o si el orquestador/dueño corre `cargo deny check` en una máquina con `cargo-deny` instalado).
- Sin otros pendientes ni bloqueos.

### Desviaciones de la spec
- Ninguna. Se mantuvieron sin tocar los archivos protegidos (`.ai-context/`, `AGENTS.md`, `tasks/README.md`, fixtures existentes) y todas las reglas de `AGENTS.md` y `.ai-context/constraints.md`.

### Revisión del orquestador (Claude, 2026-12-09, sin cuota de agy)
Revisado el diff: los eventos de `tracing` solo llevan campos de alto nivel (tipo, folio, ambiente, `track_id`,
RUT del emisor, resultado); nunca llaves, semillas, tokens, XML firmado ni datos del receptor, y la feature sigue
fuera de `default`. `security.yml` corre solo con cambios de dependencias, a mano o semanal (política de correos).
Excepción `RUSTSEC-2023-0071` justificada (solo firma local, sin descifrado RSA). Aprobado para integrar.
