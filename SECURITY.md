# Política de seguridad — sii-sdk

`sii-sdk` manipula material criptográfico tributario sensible (llaves privadas de CAF, certificados digitales X.509 / PKCS#12 y tokens de sesión del SII). Agradecemos el reporte responsable de cualquier vulnerabilidad.

## Versiones soportadas

Esta política aplica a los tres crates del workspace (`sii`, `sii-sim`, `sii-cli`):

| Versión | Soportada |
|:--|:--|
| `0.1.x` | ✅ Sí (rama activa; recibe correcciones de seguridad) |
| `< 0.1.0` | ❌ No |

## Cómo reportar una vulnerabilidad

**No publiques vulnerabilidades en Issues ni Pull Requests públicos.**

Envía tu reporte de forma privada mediante **GitHub Security Advisories**:

- Canal privado: <https://github.com/Demiannnnnn/sii-sdk/security/advisories/new>

Para agilizar el análisis, incluye:

1. Crate y versión afectada (`sii`, `sii-sim` o `sii-cli`) y *features* activas.
2. Descripción técnica de la falla y superficie afectada (firma, TED, CAF, redacción de secretos, transporte HTTP, etc.).
3. Pasos mínimos reproducibles o prueba de concepto **utilizando únicamente datos y llaves sintéticas** (nunca envíes certificados `.pfx`/`.p12`, CAF ni RUT reales).
4. Impacto estimado y, si dispones de ella, una propuesta de mitigación.

## Plazos de respuesta y divulgación

| Hito | Plazo objetivo |
|:--|:--|
| Acuse de recibo del reporte | ≤ 72 horas |
| Evaluación inicial y confirmación de severidad | ≤ 7 días corridos |
| Parche y publicación (severidad crítica o alta) | ≤ 14 días corridos |
| Parche y publicación (severidad media o baja) | ≤ 30 días corridos |

La divulgación pública se coordina tras la publicación del parche (o según el plazo acordado con quien reportó). Cuando corresponda por la normativa chilena (Leyes 21.663 o 21.719), cada integrador es responsable de cumplir sus propios plazos de notificación ante sus clientes o la autoridad.

## Alcance y riesgos conocidos documentados

**Dentro de alcance:**

- Exposición de llaves privadas, contraseñas o tokens en `Debug`, `Display`, errores o eventos `tracing` (`SEC-02`).
- Fallas en la validación de firmas XMLDSig, `FRMA` del CAF o `FRMT` del timbre (`CAF-01`, `SIG-02`, `TED-01`).
- Envío de sobres sin firma (`Error::EnvioSinFirma`) o bypass de restricciones del simulador (`127.0.0.1`).
- Vulnerabilidades en dependencias declaradas en `Cargo.lock`.

**Riesgos conocidos aceptados o fuera de alcance del SDK:**

- **SHA-1 exigido por el SII:** el algoritmo RSA-SHA1 en TED (`FRMT`), CAF (`FRMA`), semilla y XMLDSig heredado es impuesto por la especificación del SII; no puede sustituirse sin romper interoperabilidad.
- **`RUSTSEC-2023-0071` (`rsa` 0.9.x, ataque Marvin):** el aviso afecta oráculos de tiempo en descifrado PKCS#1 v1.5. `sii-sdk` no realiza descifrado RSA; solo firma localmente en el entorno del emisor y verifica firmas públicas. La excepción está documentada en [`deny.toml`](deny.toml) y en el [Informe de Seguridad](docs/informes/informe-seguridad/informe-seguridad.tex).
- **Custodia en el sistema integrador:** almacenamiento en reposo de archivos `.pfx`/`.p12`, CAF, contraseñas o bases de datos del ERP/POS que consumen el SDK.

## Controles automatizados en CI

El flujo [`.github/workflows/security.yml`](.github/workflows/security.yml) ejecuta de forma semanal y en cada cambio de `Cargo.lock` / `Cargo.toml` / `deny.toml`:

- `cargo deny --all-features --locked check advisories licenses bans sources` (usando [`deny.toml`](deny.toml)).
- `gitleaks detect` sobre el historial completo del repositorio (con excepción acotada en [`.gitleaksignore`](.gitleaksignore) solo para el fixture sintético de prueba `crates/sii/tests/fixtures/caf-33.xml`).
