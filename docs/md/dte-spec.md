# Especificación de formato DTE — sii-sdk (normativa)

Esta es la referencia normativa del SDK. Cuando el código y una tarea discrepan, mandan esta spec y
`.ai-context/`. **Los campos exactos de cada esquema XML provienen de la documentación oficial del SII**
(esquemas `DTE_v10.xsd`, `EnvioDTE_v10.xsd`, `SiiTypes_v10.xsd`, `DTE_Cesion`, etc., y el formato del CAF y
del TED). Esta spec fija el **alcance, la estructura y las reglas** que el SDK debe cumplir; los nombres y la
cardinalidad precisos de cada elemento se toman del esquema oficial y se fijan con **fixtures** validados.

> Regla de oro (LEG-01, handoff): si un detalle del esquema no está aquí ni en un fixture oficial, **no se
> inventa**: se reporta y el orquestador lo agrega citando la fuente del SII. Nunca se copia código de otras
> librerías; sí se pueden usar ejemplos de XML publicados por el SII, citando el origen en el fixture.

## 1. Fuentes oficiales (referencia de lectura)

- SII — "Formato Documentos Tributarios Electrónicos" (esquemas XSD de DTE, EnvioDTE, EnvioBOLETA).
- SII — "Formato Timbre Electrónico" (TED) y "Instructivo técnico del Código de Autorización de Folios (CAF)".
- SII — "Formato de autenticación" (semilla/token) y "Envío de DTE" (WSDL/endpoints por ambiente).
- SII — "Formato Información Electrónica de Compras y Ventas (IECV)".

Los fixtures del repo (`crates/sii/tests/fixtures/`) deben derivarse de estos esquemas/ejemplos, con un
comentario que cite la fuente. Nunca usan datos reales del dueño.

## 2. Ambientes

| Ambiente | Nombre SII | Uso |
|:--|:--|:--|
| `Certificacion` | maullin | pruebas y certificación |
| `Produccion` | palena | real |

El SDK no fija un default a producción. Los endpoints por ambiente los documenta TRANSPORT-01.

## 3. Documento (DTE)

Un `<DTE version="1.0">` contiene un `<Documento ID="...">` con, a grandes rasgos:

- `Encabezado`:
  - `IdDoc`: `TipoDTE` (33/34/39/41/52/56/61), `Folio`, `FchEmis`, y campos propios del tipo (p. ej. `IndServicio`, `FchVenc`).
  - `Emisor`: `RUTEmisor`, `RznSoc`, `GiroEmis`, `Acteco`, dirección, comuna.
  - `Receptor`: `RUTRecep`, `RznSocRecep`, dirección (en boleta el receptor puede ir mínimo).
  - `Totales`: `MntNeto`, `IVA` (19 % en afecto), `MntExe` (exento), `MntTotal`. Para 34/41 no hay IVA.
  - En boletas el emisor se escribe `RznSocEmisor` y `GiroEmisor`, no hay `Acteco` ni `TasaIVA`, `IndServicio` es obligatorio, y
    `IndMntNeto` = 2 avisa que las líneas van sin IVA (sin él, van con IVA incluido).
- `Detalle` (1..n): `NroLinDet`, `NmbItem`, `QtyItem`, `PrcItem`, `DescuentoPct`, `DescuentoMonto`, `MontoItem`, indicador de exención si
  aplica. Con descuento en porcentaje, el monto del descuento es obligatorio.
- `DscRcgGlobal` (0..20): descuento o recargo global, en `%` o en `$`, sobre lo afecto o (`IndExeDR` = 1) lo exento.
- `Referencia` (0..40): obligatoria en nota de crédito (61) y débito (56): `TpoDocRef`, `FolioRef`, `FchRef`, `CodRef`, `RazonRef`. En el
  set de certificación la primera referencia es `SET` con la razón `CASO <número>`, sin `CodRef`.
- `TED` (ver §4).
- `TmstFirma`: obligatoria; la escribe `DteTimbrado::to_xml` con el instante del timbre.
- `Signature` XMLDSig del documento (ver §6).

**Reglas que el SDK valida (DTE-02):**
- 33 (afecta): `IVA = round(MntNeto * 0.19)`, `MntTotal = MntNeto + IVA + otros`.
- 34/41 (exenta): sin `IVA`; montos en `MntExe`.
- 56/61 (ND/NC): al menos una `Referencia` válida.
- 39/41 (boletas): van en `EnvioBOLETA`, no en `EnvioDTE`.
- Montos enteros CLP (DTE-03); RUT con DV válido (DTE-04).

Cada tipo tiene un fixture `dte-<tipo>.xml` y un test de serialización que compara el XML canónico generado
contra él (DTE-01).

## 4. Timbre Electrónico (TED)

`<TED version="1.0">` contiene:

- `DD` (datos del documento a timbrar): `RE` (RUT emisor), `TD` (tipo), `F` (folio), `FE` (fecha emisión),
  `RR` (RUT receptor), `RSR` (razón social receptor), `MNT` (monto total), `IT1` (nombre del primer ítem),
  `CAF` (el bloque `<CAF>` del archivo CAF, tal cual), `TSTED` (timestamp del timbre).
- `FRMT algoritmo="SHA1withRSA"`: firma de la **cadena canónica del `DD`** con la **llave privada RSA del
  CAF**. El algoritmo RSA-SHA1 lo **exige el SII** para el TED; no se cambia (handoff).

El `DD` canónico se timbra byte a byte igual a como lo define el SII; hay un test que compara el `DD`
generado contra un fixture y verifica `FRMT` con la llave pública del CAF (TED-01). Los **datos del PDF417**
son el `<TED>` serializado; el SDK no genera el bitmap (TED-02, ADR-06).

## 5. CAF

El archivo CAF es un `<AUTORIZACION><CAF version="1.0">` con:

- `DA`: `RE` (RUT emisor), `RS`, `TD` (tipo DTE), `RNG` (`D` desde, `H` hasta), `FA` (fecha autorización),
  `RSAPK` (llave pública del timbre: `M`, `E`), `IDK`.
- `FRMA algoritmo="SHA1withRSA"`: firma del SII sobre `DA`.
- `RSASK`: **llave privada RSA** para firmar el TED (secreto).
- `RSAPUBK`: llave pública correspondiente.

El SDK (CAF-01): parsea el CAF, expone el rango y el tipo, usa `RSASK` como `Signer` del TED **sin revelar la
llave**, y valida `FRMA` contra la llave pública del SII del ambiente cuando está disponible. Un folio fuera
de `[D, H]` es `Err` (CAF-01).

## 6. Firma XMLDSig (DTE y Envío)

- Firma **enveloped** sobre el `<Documento>` (DTE) o el `<SetDTE>` (Envío), con canonicalización
  C14N determinista, digest y `SignatureMethod` que el SII acepta (ver esquema oficial; históricamente
  RSA-SHA1, con migración del SII a SHA-256 en curso — la tarea SIG-01 fija el algoritmo exacto por ambiente
  desde la documentación vigente y lo deja configurable, con fixtures).
- `KeyInfo` incluye el certificado X.509 del emisor.
- Verificación real (SIG-02): un documento con la firma o el digest alterados falla.

## 7. Envío al SII

- `EnvioDTE`: `<SetDTE ID="...">` con `Caratula` (`RutEmisor`, `RutEnvia`, `RutReceptor` = SII, `FchResol`,
  `NroResol`, `TmstFirmaEnv`, `SubTotDTE` por tipo) y 1..n `<DTE>`; firmado (§6). Límite de DTE por envío
  según el SII.
- `EnvioBOLETA`: análogo para 39/41.
- **Autenticación (AUTH-01):** `GET` semilla → firmar la semilla con el certificado → `POST` para obtener
  token → usar el token en el envío.
- **Carga (TRANSPORT-01):** `POST` del XML del envío al endpoint del ambiente → respuesta con `TrackID`.
- **Estado:** consultar por `TrackID` → `Aceptado` | `Rechazado` | `EnProceso` + detalle (ADR-04: el rechazo
  es un valor, no un `Err`).

**Boletas en producción (BOLETA-01).** No van por `DTEUpload`: tienen servicios REST propios, con semilla y token propios, hasta 500
boletas por envío y un número de envío de 15 dígitos (*Instructivo Técnico Boleta Electrónica* del SII). Los usa `BoletaClient`:

| Paso | Certificación | Producción |
|:--|:--|:--|
| `GET /recursos/v1/boleta.electronica.semilla` y `POST …token` | `apicert.sii.cl` | `api.sii.cl` |
| `POST /recursos/v1/boleta.electronica.envio` (`multipart`, respuesta JSON) | `pangal.sii.cl` | `rahue.sii.cl` |
| `GET /recursos/v1/boleta.electronica.envio/{rut}-{dv}-{trackid}` | `apicert.sii.cl` | `api.sii.cl` |

Los servidores, las rutas y el JSON de la carga salen de ejemplos publicados; **la ruta y el JSON de la consulta de estado hay que
confirmarlos con la especificación del SII** antes de producción. La certificación de boletas sigue por `DTEUpload`, según integradores.

El resumen diario de ventas (RCOF, después RVD) ya no se envía: la Res. Ex. SII N° 53 de 2022 lo eliminó desde el 1 de agosto de 2022.

## 8. Libro de compra/venta (IECV, LIBRO-01)

`<LibroCompraVenta>` con `EnvioLibro`/`Caratula` (periodo, RUT, tipo de operación) y el detalle o resumen de
documentos, firmado (§6). Alcance inicial: construcción y firma del libro; el envío usa el mismo transporte.

**Libro de compras (LIBRO-02).** El IVA de una compra se separa: con crédito en `MntIVA`, sin crédito en `IVANoRec` (1 operaciones no
gravadas o exentas · 2 fuera de plazo · 3 gasto rechazado · 4 entrega gratuita · 9 otro) y de uso común en `IVAUsoComun`, cuyo
crédito es `FctProp` × total del período. El IVA que retiene el comprador va en `OtrosImp` con código 15 y resta del total. Los
documentos en papel usan sus propios códigos (30 factura, 60 nota de crédito, 55 nota de débito). Un libro `ESPECIAL` exige
`FolioNotificacion`.

## 9. Qué NO cubre esta spec

- La impresión/representación gráfica del DTE (la hace el host con los datos del PDF417).
- La obtención del CAF desde el portal del SII (el host lo entrega).
- Tipos de DTE fuera de §3 (se agregan como tareas nuevas, extendiendo `TipoDte`).

## 10. Intercambio entre contribuyentes (INTER-01)

El emisor manda cada DTE también a su cliente, en un `EnvioDTE` cuyo `RutReceptor` es el cliente y no el SII
(`EnvioDte::con_receptor`). El cliente responde con XML firmado. Fuentes: `formato_ic.pdf` (respuestas) y `desc_19983.pdf`
(recibos) del SII.

| Documento | Raíz → parte firmada | Qué dice |
|:--|:--|:--|
| Recepción del envío | `RespuestaDTE` → `Resultado` con un `RecepcionEnvio` | si el archivo y cada DTE llegaron bien |
| Resultado comercial | `RespuestaDTE` → `Resultado` con 1 a 1000 `ResultadoDTE` | si el cliente acepta o rechaza cada DTE, con motivo |
| Recibo de mercaderías o servicios (Ley 19.983) | `EnvioRecibos` → `SetRecibos` con 1 a 1000 `Recibo`; cada `DocumentoRecibo` va además firmado | que lo comprado se recibió, dónde y quién lo declara |

**Códigos del envío** (`EstadoRecepEnv`): 0 conforme · 1 error de schema · 2 error de firma · 3 RUT receptor no corresponde ·
90 archivo repetido · 91 archivo ilegible · 99 otros.
**Códigos de cada DTE** (`EstadoRecepDTE`): 0 recibido · 1 error de firma · 2 error en RUT emisor · 3 error en RUT receptor ·
4 DTE repetido · 99 otros.
**Resultado comercial** (`EstadoDTE`): 0 aceptado · 1 aceptado con discrepancia · 2 rechazado; 1 y 2 exigen motivo.

- El recibo solo existe para los tipos 33, 34, 43, 46 y 52, y lleva un texto legal fijo. Firmarlo es un acto de la empresa: el
  host lo arma solo cuando una persona con esa facultad confirma la entrega.
- El SDK revisa firma y RUT. El host agrega lo que solo él sabe: si el archivo ya había llegado, y si el certificado del emisor
  está vigente y autorizado.
- Los nombres de etiquetas y el texto exacto de `Declaracion` salen de los esquemas `RespuestaEnvioDTE_v10.xsd`,
  `EnvioRecibos_v10.xsd` y `Recibos_v10.xsd`, que **no se pudieron abrir al programar**: hay que validar los tres fixtures con
  `xmllint` antes de usarlos en la certificación (ver el Reporte de INTER-01).

## 11. Firma dentro de un sobre y codificación (FIX-12)

- La firma se calcula sobre la forma canónica del elemento **en su lugar**: con los espacios de nombres que hereda de la raíz, sin
  repetir los ya declarados, y con las firmas de los DTE interiores como parte del contenido (C14N 1.0 §2.2 y §2.3).
- `<DTE>` y `<Recibo>` declaran los mismos espacios de nombres que la raíz del sobre, así su firma vale dentro y fuera de él.
- El SDK arma y firma en UTF-8, y el archivo final va en ISO-8859-1, como dice su declaración: `SiiClient` lo convierte al subir y
  `codificar_iso_8859_1` lo hace para guardarlo o mandarlo a un cliente. La firma no cambia con la conversión. El timbre se firma
  en ISO-8859-1, así que solo queda válido en el archivo convertido.
