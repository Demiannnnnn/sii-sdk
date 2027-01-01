# TASK-BOLETA-01: Envío de boletas en producción por su propio servicio

| Atributo | Detalle |
|:--|:--|
| **ID** | `BOLETA-01` |
| **Estado** | 🟡 integrada el 2026-12-31 por el dueño, con sus correcciones (`3582d22`); falta confirmar la consulta de estado con la especificación oficial |
| **Depende de** | FIX-13 |
| **Rama** | `dev/boleta-01-rest` |
| **Prioridad** | P1 (sin esto no se emiten boletas reales) |

## 1. Contexto

`SiiClient::enviar_boleta` sube el `EnvioBOLETA` a `DTEUpload`, igual que una factura. El *Instructivo Emisión Boleta Electrónica* del SII dice que
las boletas usan servicios REST en servidores distintos de palena y maullin, con **semilla y token propios** (el de facturas no sirve) y un
máximo de **500 boletas por envío**. Su número de envío tiene 15 dígitos.

La especificación (OpenAPI) está en `https://www4c.sii.cl/bolcoreinternetui/api/`. No se pudo leer desde la nube: hay que abrirla en un
navegador y copiar de ahí las rutas, los campos y los estados.

Datos de fuentes no oficiales, **por confirmar con esa especificación**: el envío es un `POST` multipart a
`/recursos/v1/boleta.electronica.envio` en `pangal.sii.cl` (certificación) y `rahue.sii.cl` (producción), con `rutSender`, `dvSender`, `rutCompany`,
`dvCompany` y `archivo`, y responde JSON con `trackid` y `estado`. También hay reportes de que la certificación de boletas sigue por `DTEUpload`.

## 2. Requerimientos

- **RF-01** Semilla y token de boletas, separados de los de facturas.
- **RF-02** Envío y consulta de estado, con los mismos tipos `ResultadoUpload` y `EstadoEnvio`.
- **RF-03** `EnvioBoleta` rechaza más de 500 documentos.
- **RF-04** `sii-sim` simula el servicio.
- **RF-05** Registro de Ventas Diario (antes RCOF): el instructivo lo da por obligatorio. Confirmar si sigue vigente antes de programarlo.

## 3. Tests

Cada estado de la especificación, token vencido, respuesta que no es JSON, 501 boletas.

## Reporte
### 2026-12-30 (rama `dev/nube-1230-sin-probar`)

**Escrito, sin compilar ni probar.**

- RF-01/02: `sii::BoletaClient` con el tipo `TokenBoleta` (no se puede pasar el de facturas). Reutiliza `ResultadoUpload` y la
  clasificación de `EstadoEnvio`; además entrega las boletas con error o reparo (`BoletaObservada`), que el SII solo lista ahí.
- RF-03: `EnvioBoleta::agregar` rechaza la 501.
- RF-04: `sii-sim` responde las cuatro rutas y rechaza el token de facturas.
- RF-05: **no se programa**. El resumen diario se eliminó desde el 1 de agosto de 2022
  ([Res. Ex. SII N° 53 de 2022](https://www.sii.cl/normativa_legislacion/resoluciones/2022/reso53.pdf)); las boletas recibidas pasan
  solas al Registro de Compras y Ventas.
- Un error de red o una respuesta que no se entiende es `Error::Transport`, nunca un rechazo: el sobre pudo llegar.

**Confirmado con fuente oficial:** servicios y token propios, 500 por envío, número de 15 dígitos, consulta por número de envío.
**De ejemplos publicados, no oficiales:** servidores, rutas, campos del formulario y JSON de la carga.
**Por confirmar en `https://www4c.sii.cl/bolcoreinternetui/api/` (abrir en un navegador):** ruta y JSON de la consulta de estado
(`estadistica`, `detalle_rep_rech`), sus códigos, y si la certificación de boletas acepta este servicio o solo `DTEUpload`.

**Falta:** el gateway de gestión debe elegir `BoletaClient` para 39/41 en producción; el CLI sigue en `DTEUpload`.

Para probar: `cargo test -p sii --test boleta_api`, `cargo test -p sii-sim --test boleta_tests` y toda la batería.

**Integrada el 2026-12-31.** El dueño la corrigió en su equipo (`3582d22`) y la unió a `develop-AGENTS-skip-ci`; lo que este
Reporte dice de "sin compilar ni probar" es de antes de eso.
