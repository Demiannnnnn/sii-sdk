# TASK-FIX-13: Campos que exige el formato oficial y descuentos

| Atributo | Detalle |
|:--|:--|
| **ID** | `FIX-13` |
| **Estado** | ✅ integrada el 2026-12-31 por el dueño, con sus correcciones (`3582d22`) |
| **Depende de** | DTE-01, TED-01 |
| **Rama** | `dev/nube-1230-sin-probar` |
| **Prioridad** | P0 (bloquea CERT-99) |

## 1. Contexto

Al preparar el set de certificación se comparó el XML del SDK con los formatos publicados por el SII: *Formato Documentos
Tributarios Electrónicos* v2.5 (2026-02) y *Formato Boletas Electrónicas de Ventas y Servicios* v4.2 (2025-09-08). Los fixtures se habían
escrito con la misma idea que el código, así que los tests no veían estas diferencias:

1. **Faltaba la fecha y hora de la firma** (`TmstFirma`), obligatoria en todo DTE.
2. **La boleta usaba el encabezado de la factura.** Su emisor se escribe `RznSocEmisor` y `GiroEmisor`, no lleva `Acteco` ni `TasaIVA`, y exige
   `IndServicio`. El constructor de boletas suma el IVA sobre las líneas, y sin `IndMntNeto` el SII las lee con IVA incluido.
3. **`FmaPago` iba después de `FchVenc`.** El orden oficial es `FmaPago`, `TermPagoCdg`, `FchVenc`.
4. **No había descuentos**, ni por línea ni globales, y el set básico los usa.
5. **Una nota no aceptaba la referencia `SET`**, que va sin código junto a la del documento que corrige.

## 2. Requerimientos

- **RF-01** `DteTimbrado::to_xml` escribe `TmstFirma` después del timbre, con su mismo instante.
- **RF-02** Encabezado y referencias de boleta según su formato; `IndServicio` es 3 si no se indica.
- **RF-03** `Detalle::descuento`, `DescuentoRecargoGlobal` y `Dte::con_descuentos_globales`. El SDK los escribe; no recalcula los totales.
- **RF-04** Una nota exige al menos una referencia con `CodRef` y razón; las demás pueden ir sin código.

## 3. Tests

`crates/sii/tests/dte_model.rs` (al final) y `ted.rs`. Los fixtures `dte-39.xml` y `dte-41.xml` se corrigieron a mano.

## Reporte

- **Estado:** programada, **sin compilar ni probar**.
- **Cambio visible:** `Detalle`, `IdDoc` y `Dte` tienen campos públicos nuevos; quien los construya campo por campo debe agregarlos.
- **Por confirmar en el Mac:** validar una factura, una nota y una boleta firmadas con `xmllint --schema` contra los `.xsd` oficiales. El
  nombre `TmstFirma` viene del esquema (el documento de formato solo describe el campo) y conviene verlo ahí.
- **Encontrado y no resuelto:** `QtyItem` es entero y el formato admite 6 decimales; el envío de boletas en producción va por otro
  servicio (tarea `BOLETA-01`).

**Integrada el 2026-12-31.** El dueño la corrigió en su equipo (`3582d22`) y la unió a `develop-AGENTS-skip-ci`; lo que este
Reporte dice de "sin compilar ni probar" es de antes de eso.
