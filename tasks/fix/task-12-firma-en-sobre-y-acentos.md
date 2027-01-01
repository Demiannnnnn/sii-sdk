# TASK-FIX-12: Firma del sobre según C14N y documentos con acentos

| Atributo | Detalle |
|:--|:--|
| **ID** | `FIX-12` |
| **Estado** | ✅ integrada el 2026-12-31 por el dueño, con sus correcciones (`3582d22`) |
| **Depende de** | SIG-01, ENVIO-01, TED-01 |
| **Rama** | `dev/nube-1230-sin-probar` |
| **Prioridad** | P0 (bloquea CERT-99) |

## 1. Contexto

Encontrado al programar INTER-01, leyendo el código contra la norma. Los tests no lo veían porque el SDK firmaba y verificaba con la
misma regla: cuadraba consigo mismo, pero otro lector de XML calcula otra cosa.

1. **Un documento con acentos no se podía firmar.** El timbre va en ISO-8859-1 y se pegaba tal cual en un XML en UTF-8. Con
   una `ñ` en el nombre del cliente o en el primer ítem, `sign_dte` devolvía `Error::Xml`.
2. **La firma del sobre no seguía C14N 1.0.** No incluía los espacios de nombres heredados de la raíz y dejaba fuera las firmas de
   los DTE interiores. El SII habría rechazado todo `EnvioDTE`, `EnvioBOLETA` y libro.
3. **El archivo decía ISO-8859-1 y viajaba en UTF-8.** Con acentos, el SII habría leído otro texto y otra firma.

## 2. Requerimientos

- **RF-01** Firmar y verificar con la forma canónica del elemento en su lugar.
- **RF-02** `<DTE>` declara los espacios de nombres del sobre al firmarse.
- **RF-03** El timbre se inserta en la codificación del documento y vuelve a sus bytes originales en el archivo final.
- **RF-04** El cliente sube el XML en la codificación que declara.

## 3. Tests

`crates/sii/tests/firma_en_sobre.rs` (la forma canónica esperada está escrita a mano desde la norma) y los de `xml_doc`.

## Reporte

- **Estado:** programada, **sin compilar ni probar** (pedido del dueño, 2026-12-30: él prueba en local).
- **Hecho:** módulo interno `xml_doc` (árbol XML y C14N inclusivo); `signature` firma y verifica con él; `sign_dte` agrega los espacios de
  nombres; `DteTimbrado::to_xml`, `SiiClient::enviar_raw` y la función pública `codificar_iso_8859_1`.
- **Cambio visible:** el DTE firmado empieza con `<DTE xmlns="http://www.sii.cl/SiiDte" xmlns:xsi="…" version="1.0">`. `to_xml` sin firmar no
  cambió. Las firmas de sobres hechas antes ya no verifican (solo existían en pruebas).
- **Nuevo rechazo:** un ID repetido en el documento falla la verificación, para que nadie envuelva un documento firmado con otro.
- **Por confirmar en CERT-99:** que el SII acepta el DTE con `xmlns:xsi`. La norma lo permite y es lo que hace válida la firma dentro y
  fuera del sobre. Para volver atrás: quitarlo de `DTE_NAMESPACES`.
- **Consumidores:** `sii-gateway` de `gestion-comercial` fija el SDK por `rev`: hay que subirlo cuando esto quede probado. Al entregar
  el XML a un cliente debe pasar por `codificar_iso_8859_1`.

**Integrada el 2026-12-31.** El dueño la corrigió en su equipo (`3582d22`) y la unió a `develop-AGENTS-skip-ci`; lo que este
Reporte dice de "sin compilar ni probar" es de antes de eso.
