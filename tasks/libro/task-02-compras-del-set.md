# TASK-LIBRO-02: Documentos en papel e IVA sin crédito en el libro de compras

| Atributo | Detalle |
|:--|:--|
| **ID** | `LIBRO-02` |
| **Estado** | ✅ integrada el 2026-12-31 por el dueño, con sus correcciones (`3582d22`) |
| **Depende de** | LIBRO-01 |
| **Rama** | `dev/nube-1230-sin-probar` |
| **Prioridad** | P0 (bloquea CERT-99) |

## 1. Contexto

El set de certificación trae un libro de compras con casos que LIBRO-01 no podía escribir: facturas y notas en papel (30 y 60),
IVA de uso común con factor de proporcionalidad, una entrega gratuita y una factura de compra con retención total del IVA. Fuente:
`formato_iecv.pdf` del SII (campos y orden de las secciones 3.3 y 3.4, códigos de la 4 y de `CodIVANoRec`) e
`inst_set_pruebas.pdf` (carátula: libro `ESPECIAL`, envío `TOTAL`, folio de notificación 1 en ventas y 2 en compras).

## 2. Requerimientos

- **RF-01** `TipoDocLibro`: cualquier código del formato, no solo los DTE que emite el SDK.
- **RF-02** En cada compra, `IVANoRec`, `IVAUsoComun` y `OtrosImp`; en el resumen, sus totales con `FctProp` y `TotCredIVAUsoComun`.
- **RF-03** Lo que el formato no admite es un error antes de firmar: libro `ESPECIAL` sin folio, IVA de uso común sin factor, nombre
  de más de 50 caracteres, boletas o guías en el detalle.

## 3. Tests

Un libro de compras con los siete casos del set (montos inventados), su firma, los rechazos de RF-03, el factor y JSON.

## 4. DoD

AGENTS.md §8.

## Reporte

**2026-12-30. Programada en la nube: no se compiló ni se corrió ningún test.**

- **Decisiones:** `MntIVA` lleva solo el IVA con crédito; el resto va en su campo, y el total los suma todos. La retención total
  (código 15) resta del total. Con cualquier otro impuesto hay que indicar `mnt_total`, porque solo el documento dice si suma o
  resta. El factor se escribe sin ceros finales (`0.6`), como pide la regla de decimales del formato.
- **Por confirmar en la certificación:** el SII no dice cómo redondear `TotCredIVAUsoComun`. Se redondea al peso más cercano. El
  ejemplo de `casos_iecv.pdf` (22.876 × 0,6 = 13.725) calza con truncar, pero sus propias cifras no cuadran entre sí.
- **Cambios incompatibles:** `DetalleLibro` y `TotalesPeriodo` tienen campos nuevos y su tipo de documento es `TipoDocLibro` (los
  constructores siguen aceptando `TipoDte`, y el JSON anterior se lee igual).
- **Por correr:** los comandos de AGENTS.md §8, y validar con `xmllint` contra `LibroCV_v10.xsd` el XML del test
  `a_purchase_ledger_separates_each_kind_of_iva`: el orden de los campos sale del PDF, no del esquema.

**Integrada el 2026-12-31.** El dueño la corrigió en su equipo (`3582d22`) y la unió a `develop-AGENTS-skip-ci`; lo que este
Reporte dice de "sin compilar ni probar" es de antes de eso.
