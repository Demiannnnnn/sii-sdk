# TASK-BOLETA-01: Envío de boletas en producción por su propio servicio

| Atributo | Detalle |
|:--|:--|
| **ID** | `BOLETA-01` |
| **Estado** | ⬜ pendiente |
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
_(lo completa el implementador)_
